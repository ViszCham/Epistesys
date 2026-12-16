//! A declared finite context, not natural-language fact extraction.
use super::{claim, OriginalProductError};
use lc631_analysis::creativity_measurement::{
    set_distance, ComponentMetric, ComponentReport, ComponentState, Feature, IndependenceStatus,
    InputBasis, Rational, SemanticValidation,
};
use lc631_substrate::{resource::ResourceReservationView, Digest32};
use sha2::{Digest, Sha256};

pub struct GivenMutableContext(Vec<(String, bool, bool)>);

impl GivenMutableContext {
    pub(super) fn new(rows: &[(String, bool, bool)]) -> Result<Self, String> {
        if rows.len() > 32
            || rows.iter().any(|(name, _, _)| {
                name.is_empty()
                    || name.len() > 32
                    || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            })
        {
            return Err("product_score:invalid_mutable_context".into());
        }
        let mut ordered = rows.to_vec();
        ordered.sort_unstable();
        if ordered.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("product_score:duplicate_mutable_fact".into());
        }
        Ok(Self(ordered))
    }

    pub(super) fn measure(
        &self,
        template: &ComponentReport,
        view: &ResourceReservationView<'_>,
    ) -> Result<ComponentReport, OriginalProductError> {
        let _scratch = claim(view, 64 * 1024).map_err(OriginalProductError::Cost)?;
        let (interval, probe_set, payload) =
            self.compute().map_err(OriginalProductError::Assessment)?;
        let definition = given_context_definition();
        let mut binding = template.binding;
        binding.producer = definition;
        binding.result = payload;
        Ok(ComponentReport {
            metric: ComponentMetric::ContextDistance,
            definition,
            binding,
            probe_set,
            oracle: definition,
            dependency_group: template.dependency_group,
            evidence_payload: payload,
            basis: InputBasis::Given,
            validation: SemanticValidation::Unassessed,
            independence: IndependenceStatus::SharedDependency,
            state: ComponentState::Measured(interval),
        })
    }

    fn compute(
        &self,
    ) -> Result<
        (
            lc631_analysis::creativity_measurement::RationalInterval,
            Digest32,
            Digest32,
        ),
        lc631_analysis::creativity_measurement::MeasurementError,
    > {
        let one = Rational::from_integer(1.into());
        let (mut universe, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
        let mut probes = Sha256::new();
        let mut evidence = Sha256::new();
        probes.update(b"epistesys.original-product.given-context.universe.v1");
        evidence.update(b"epistesys.original-product.given-context.evidence.v1");
        for (name, baseline, target) in &self.0 {
            let key = name.as_bytes();
            universe.push(Feature {
                canonical_payload: key,
                weight: &one,
            });
            probes.update([key.len() as u8]);
            probes.update(key);
            evidence.update([key.len() as u8]);
            evidence.update(key);
            evidence.update([u8::from(*baseline), u8::from(*target)]);
            if *baseline {
                left.push(key);
            }
            if *target {
                right.push(key);
            }
        }
        Ok((
            set_distance(&universe, &left, &right)?,
            Digest32::from_bytes(probes.finalize().into()),
            Digest32::from_bytes(evidence.finalize().into()),
        ))
    }
}

pub(super) fn given_context_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.given-context.equal-weights-k3.v1").into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declared_facts_use_exact_k3_and_reject_duplicate_names() {
        let shared = ("shared".into(), true, true);
        let additional = ("additional".into(), false, true);
        let absent = ("absent".into(), false, false);
        let expected = |n, d| {
            lc631_analysis::creativity_measurement::RationalInterval::exact_ratio(n, d).unwrap()
        };
        assert_eq!(
            GivenMutableContext::new(&[shared.clone(), additional, absent])
                .unwrap()
                .compute()
                .unwrap()
                .0,
            expected(1, 2)
        );
        assert_eq!(
            GivenMutableContext::new(std::slice::from_ref(&shared))
                .unwrap()
                .compute()
                .unwrap()
                .0,
            expected(0, 1)
        );
        assert!(GivenMutableContext::new(&[shared.clone(), shared]).is_err());
    }
}
