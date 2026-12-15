//! Exact two-atom Boolean clause profile. Atom meanings remain uninterpreted.
use crate::{
    description_measurement as desc,
    facet_ledger::{ComparisonScope, Revision, ScopeId, TransformId},
    joint_selection::SelectionPins,
    original_score_pending::owned_components::{
        CollectionPlan, ComponentOwnerRef, OwnedComponentCollection,
    },
    reconstruction_measurement as recon,
};
use lc631_analysis::creativity_measurement::{
    formula::OriginalFormula, CandidateSubject, ComponentMetric, Rational,
};
use lc631_core::context::{ContextRevision, ContextScope};
use lc631_solvers::typed_query::{BoolExpr, BoolSymbolId, SmtStatusQuery};
use lc631_substrate::{
    resource::ResourceReservationView,
    semantic_term::{decode, encode, Term, TermLimits},
    source::{SourceSpan, SourceStore},
    Digest32,
};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum ProfileError {
    Binding,
    MissingCost,
    Resource(lc631_substrate::resource::ResourceError),
    Codec(lc631_substrate::semantic_term::TermError),
    Reconstruction(recon::Error),
    Description(desc::Error),
    Collection(crate::original_score_pending::owned_components::Error),
}

const LIMITS: TermLimits = TermLimits {
    max_bytes: 256,
    max_nodes: 16,
    max_depth: 8,
};

#[derive(Clone, Copy)]
pub(super) struct Atom {
    pub symbol: BoolSymbolId,
    pub span: SourceSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Connective {
    And,
    Or,
}

impl Connective {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "and" => Some(Self::And),
            "or" => Some(Self::Or),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::And => "and",
            Self::Or => "or",
        }
    }

    fn apply(self, left: bool, right: bool) -> bool {
        match self {
            Self::And => left && right,
            Self::Or => left || right,
        }
    }
}

pub(super) struct SourceProfile<'a> {
    names: [&'a str; 2],
    symbols: [BoolSymbolId; 2],
    relation: Connective,
}

#[derive(Debug)]
pub struct DescriptionObservation {
    pub binding: Digest32,
    pub baseline_bits: u64,
    pub candidate_bits: u64,
    pub valuations_checked: u8,
}

impl<'a> SourceProfile<'a> {
    pub(super) fn capture(
        source: &'a SourceStore,
        clause: SourceSpan,
        atoms: &[Atom],
    ) -> Option<Self> {
        let [first, second] = atoms else { return None };
        let (left, right) = if first.span.start() <= second.span.start() {
            (first, second)
        } else {
            (second, first)
        };
        let text = source.slice(clause).ok()?;
        let offset = |point: usize| point.checked_sub(clause.start());
        let start = offset(left.span.start())?;
        let left_end = offset(left.span.end())?;
        let right_start = offset(right.span.start())?;
        let end = offset(right.span.end())?;
        if !matches!(text.get(..start)?, "" | "if ") || !matches!(text.get(end..)?, "" | ".") {
            return None;
        }
        let relation = Connective::parse(
            text.get(left_end..right_start)?
                .strip_prefix(' ')?
                .strip_suffix(' ')?,
        )?;
        let names = [
            source.slice(left.span).ok()?,
            source.slice(right.span).ok()?,
        ];
        if names[0] == names[1]
            || left.symbol == right.symbol
            || names.iter().any(|name| {
                name.is_empty()
                    || name.len() > 32
                    || !name.bytes().all(|byte| byte.is_ascii_lowercase())
                    || matches!(*name, "and" | "or" | "not" | "if")
            })
        {
            return None;
        }
        Some(Self {
            names,
            symbols: [left.symbol, right.symbol],
            relation,
        })
    }

    pub(super) fn observe(
        &self,
        generated: &SmtStatusQuery,
        context: ContextRevision,
        scope: ContextScope,
        candidate_identity: Digest32,
        view: &ResourceReservationView<'_>,
    ) -> Result<DescriptionObservation, ProfileError> {
        view.check().map_err(ProfileError::Resource)?;
        let [expression] = generated.assertions() else {
            return Err(ProfileError::Binding);
        };
        let baseline = encode(
            &Term::Apply(
                self.relation.name().into(),
                self.names.map(|name| Term::Symbol(name.into())).into(),
            ),
            LIMITS,
        )
        .map_err(ProfileError::Codec)?;
        let candidate =
            encode(&self.generated_term(expression, 0)?, LIMITS).map_err(ProfileError::Codec)?;
        let checked = self.check_inverse(&candidate)?;
        Self::measure(
            &baseline,
            &candidate,
            context,
            scope,
            candidate_identity,
            checked,
            view,
        )
    }

    fn generated_term(&self, expr: &BoolExpr, depth: u8) -> Result<Term, ProfileError> {
        if depth >= 4 {
            return Err(ProfileError::Binding);
        }
        let convert = |expr| self.generated_term(expr, depth + 1);
        match expr {
            BoolExpr::Variable(id) => self
                .symbols
                .iter()
                .position(|symbol| symbol == id)
                .map(|index| Term::Symbol(self.names[index].into()))
                .ok_or(ProfileError::Binding),
            BoolExpr::Not(child) => Ok(Term::Apply("not".into(), vec![convert(child)?])),
            BoolExpr::And(children) | BoolExpr::Or(children) => {
                let [left, right] = children.as_slice() else {
                    return Err(ProfileError::Binding);
                };
                let op = if matches!(expr, BoolExpr::And(_)) {
                    "and"
                } else {
                    "or"
                };
                Ok(Term::Apply(
                    op.into(),
                    vec![convert(left)?, convert(right)?],
                ))
            }
            _ => Err(ProfileError::Binding),
        }
    }

    // Consume the emitted bytes independently of the lowering and formal validator.
    // Accept only an inverse using each exact source spelling in the original order.
    fn check_inverse(&self, bytes: &[u8]) -> Result<u8, ProfileError> {
        let term = decode(bytes, LIMITS).map_err(ProfileError::Codec)?;
        let Term::Apply(negation, outer) = term else {
            return Err(ProfileError::Binding);
        };
        if negation != "not" {
            return Err(ProfileError::Binding);
        }
        let [Term::Apply(op, operands)] = outer.as_slice() else {
            return Err(ProfileError::Binding);
        };
        let relation = Connective::parse(op).ok_or(ProfileError::Binding)?;
        let [left, right] = operands.as_slice() else {
            return Err(ProfileError::Binding);
        };
        for (operand, name) in [left, right].into_iter().zip(self.names) {
            let Term::Apply(op, args) = operand else {
                return Err(ProfileError::Binding);
            };
            let [Term::Symbol(actual)] = args.as_slice() else {
                return Err(ProfileError::Binding);
            };
            if op != "not" || actual != name {
                return Err(ProfileError::Binding);
            }
        }
        let mut checked = 0;
        for left in [false, true] {
            for right in [false, true] {
                let restored = !relation.apply(!left, !right);
                if self.relation.apply(left, right) != restored {
                    return Err(ProfileError::Binding);
                }
                checked += 1;
            }
        }
        Ok(checked)
    }

    fn measure(
        baseline: &[u8],
        target: &[u8],
        context: ContextRevision,
        scope: ContextScope,
        candidate_identity: Digest32,
        checked: u8,
        view: &ResourceReservationView<'_>,
    ) -> Result<DescriptionObservation, ProfileError> {
        let digest = |bytes: &[u8]| Digest32::from_bytes(Sha256::digest(bytes).into());
        let baseline_digest = digest(baseline);
        let target_digest = digest(target);
        let fixed = [recon::ProbeSpec {
            path: vec![],
            kind: recon::FeatureKind::NodeKind,
            weight: Rational::from_integer(1.into()),
        }];
        let plan = recon::ProtectedFeatureSet::capture(
            baseline,
            &fixed,
            context,
            ComparisonScope {
                id: ScopeId(*scope.comparison().as_bytes()),
                baseline: Revision(*baseline_digest.as_bytes()),
                root_goal: Revision(*scope.goal().as_bytes()),
                probes: Revision(*scope.probes().as_bytes()),
                policy: Revision(*scope.semantics().as_bytes()),
            },
            view,
        )
        .map_err(ProfileError::Reconstruction)?;
        let baseline_owner =
            recon::produce(&plan, baseline, view).map_err(ProfileError::Reconstruction)?;
        let candidate_owner =
            recon::produce(&plan, target, view).map_err(ProfileError::Reconstruction)?;
        let input = desc::ReconstructionInput {
            owner: &baseline_owner,
            plan: &plan,
            target: baseline,
            context,
            transform: TransformId(*baseline_digest.as_bytes()),
        };
        // The bit-length baseline is the actual encoded source, not a supplied score.
        let baseline_bits = baseline_owner
            .bundle_bits()
            .ok_or(ProfileError::MissingCost)?;
        let root = desc::RootPlan::capture(input, baseline_bits, view)
            .map_err(ProfileError::Description)?;
        let description = desc::produce(
            &root,
            desc::ReconstructionInput {
                owner: &candidate_owner,
                target,
                transform: TransformId(*candidate_identity.as_bytes()),
                ..input
            },
            view,
        )
        .map_err(ProfileError::Description)?;
        let pins = SelectionPins {
            source: context.source(),
            scope,
            baseline: baseline_digest,
            hard_invariants: digest(b"opaque-atom-profile.no-hard-invariant-authority"),
            policy: scope.semantics(),
            goal_profile: None,
            evidence_revision: candidate_identity,
        };
        let plan = CollectionPlan::declared_subset(
            pins,
            OriginalFormula::F1V1,
            &[ComponentMetric::DescriptionBits],
        )
        .map_err(ProfileError::Collection)?;
        let subject = CandidateSubject {
            scope: scope.comparison(),
            baseline: baseline_digest,
            source: context.source().digest(),
            context: context.interpretation_digest(),
            candidate: target_digest,
            target: target_digest,
        };
        let owners = [ComponentOwnerRef::Description(&description)];
        let collection = OwnedComponentCollection::capture(&plan, subject, &owners, view)
            .map_err(ProfileError::Collection)?;
        collection
            .with_current(view, |current| {
                let report = current
                    .assessment()
                    .and_then(|value| value.get(ComponentMetric::DescriptionBits))
                    .ok_or(ProfileError::Binding)?;
                let mut binding = Sha256::new();
                binding.update(b"epistesys.two-atom-description-and-inverse.v1\0");
                binding.update(candidate_identity.as_bytes());
                binding.update(report.evidence_payload.as_bytes());
                binding.update([checked]);
                let candidate_bits = candidate_owner
                    .bundle_bits()
                    .ok_or(ProfileError::MissingCost)?;
                Ok(DescriptionObservation {
                    binding: Digest32::from_bytes(binding.finalize().into()),
                    baseline_bits,
                    candidate_bits,
                    valuations_checked: checked,
                })
            })
            .map_err(ProfileError::Collection)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn restricted_inverse_requires_actual_atoms_and_preserved_truth_table() {
        let source = SourceStore::new(Arc::from("if ready and safe."), 64).unwrap();
        let atoms = [
            Atom {
                symbol: BoolSymbolId::new(1),
                span: SourceSpan::checked(&source, 3, 8).unwrap(),
            },
            Atom {
                symbol: BoolSymbolId::new(2),
                span: SourceSpan::checked(&source, 13, 17).unwrap(),
            },
        ];
        let clause = SourceSpan::checked(&source, 0, source.text().len()).unwrap();
        let profile = SourceProfile::capture(&source, clause, &atoms).unwrap();
        assert!(SourceProfile::capture(&source, clause, &atoms[..1]).is_none());
        let foreign = SourceStore::new(Arc::from("if ready xor safe."), 64).unwrap();
        let foreign_clause = SourceSpan::checked(&foreign, 0, foreign.text().len()).unwrap();
        assert!(SourceProfile::capture(&foreign, foreign_clause, &atoms).is_none());
        let wrong_connective = atoms.map(|atom| Atom {
            span: SourceSpan::checked(&foreign, atom.span.start(), atom.span.end()).unwrap(),
            ..atom
        });
        assert!(SourceProfile::capture(&foreign, foreign_clause, &wrong_connective).is_none());

        let inverse = |op: &str, right: &str| {
            let not = |child| Term::Apply("not".into(), vec![child]);
            encode(
                &not(Term::Apply(
                    op.into(),
                    vec![
                        not(Term::Symbol("ready".into())),
                        not(Term::Symbol(right.into())),
                    ],
                )),
                LIMITS,
            )
            .unwrap()
        };
        assert_eq!(profile.check_inverse(&inverse("or", "safe")).unwrap(), 4);
        assert!(profile.check_inverse(&inverse("and", "safe")).is_err());
        assert!(profile.check_inverse(&inverse("or", "other")).is_err());
        assert!(profile.check_inverse(&[255]).is_err());
    }
}
