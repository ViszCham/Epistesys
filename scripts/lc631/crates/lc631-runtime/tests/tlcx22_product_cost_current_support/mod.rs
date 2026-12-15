//! Actual current-owner contract. New profile only; no strict formula/normal128 closure.
mod atoms;
mod checks;
mod code;
mod declarations;
mod expected;
mod lifecycle;
mod metadata;
mod models;
mod native;
mod resources;
mod wire;
use lc631_runtime::product_cost::{
    capture_baseline_current, declare_cost_profile, measure_candidate_current,
    stage_b_copy_pack_package_v1, CostError, NativeProductInput, ProfileSpec,
};
use lc631_substrate::Digest32;
pub use native::Options;

pub struct Snapshot {
    pub source_bundle: Vec<u8>,
    pub target_bundle: Vec<u8>,
    pub raw_envelope: Vec<u8>,
    pub k0: u64,
    pub k: u64,
    pub baseline_binding: Digest32,
    pub candidate_binding: Digest32,
}
pub fn positive(options: Options) -> Snapshot {
    native::with_fixture(options, |fixture| {
        let declarations = expected::declarations(fixture.cases);
        let dictionary = expected::dictionary(declarations.clone());
        let package = stage_b_copy_pack_package_v1(&dictionary).unwrap();
        assert_eq!(package.dictionary(), dictionary);
        let profile = declare_cost_profile(
            ProfileSpec::copy_pack_tree_v1(package.as_inline().runtime),
            fixture.view,
        )
        .unwrap();
        let owners = fixture.input.owners;
        let saved = [
            owners.baseline_description.historical_report().clone(),
            owners.target_description.historical_report().clone(),
            owners.baseline_risk.historical_report().clone(),
            owners.target_risk.historical_report().clone(),
        ];
        let saved_lineage = *owners
            .baseline_description
            .lineage_current(fixture.view)
            .unwrap();
        let baseline =
            capture_baseline_current(&profile, &fixture.input, package.as_inline(), fixture.view)
                .unwrap();
        let base = baseline.historical_report();
        checks::whole_bundle(base, package.as_inline(), &fixture.expected_source);
        checks::reconstructed(base, &fixture.expected_source);
        assert_eq!(base.baseline_bits(), None);
        let candidate =
            measure_candidate_current(&baseline, &fixture.input, package.as_inline(), fixture.view)
                .unwrap();
        candidate
            .with_current(&baseline, &fixture.input, fixture.view, |current| {
                checks::borrowed(&current, &fixture, &declarations);
                checks::whole_bundle(
                    current.cost(),
                    package.as_inline(),
                    &fixture.expected_target,
                );
                checks::reconstructed(current.cost(), &fixture.expected_target);
                assert_eq!(current.cost().baseline_bits(), Some(base.bits()));
            })
            .unwrap();
        // Fresh SECOND actual candidate uses the SAME captured K0 owner. Its
        // target ports differ; baseline identity must not contain target ports.
        let second = measure_candidate_current(
            &baseline,
            &fixture.second,
            package.as_inline(),
            fixture.view,
        )
        .unwrap();
        second
            .with_current(&baseline, &fixture.second, fixture.view, |current| {
                checks::whole_bundle(
                    current.cost(),
                    package.as_inline(),
                    &fixture.expected_source,
                );
                checks::reconstructed(current.cost(), &fixture.expected_source);
                assert_eq!(current.cost().baseline_bits(), Some(base.bits()));
                assert_ne!(
                    current.cost().binding(),
                    candidate.historical_report().binding()
                );
            })
            .unwrap();
        assert!(candidate
            .with_current(&baseline, &fixture.second, fixture.view, |_| ())
            .is_err());
        assert!(second
            .with_current(&baseline, &fixture.input, fixture.view, |_| ())
            .is_err());
        assert_eq!(owners.baseline_description.historical_report(), &saved[0]);
        assert_eq!(owners.target_description.historical_report(), &saved[1]);
        assert_eq!(owners.baseline_risk.historical_report(), &saved[2]);
        assert_eq!(owners.target_risk.historical_report(), &saved[3]);
        assert_eq!(
            owners
                .baseline_description
                .lineage_current(fixture.view)
                .unwrap(),
            &saved_lineage
        );
        // Legacy observations remain legacy; new costs did not retag them.
        assert!(!base.bundle_bytes().is_empty());
        assert_eq!(
            lc631_runtime::product_correspondence::inspect_native_current(
                fixture.input.plan,
                fixture.input.baseline,
                fixture.input.target,
                owners,
                fixture.view
            )
            .unwrap()
            .with_current(fixture.view, |old| old.scalar_status())
            .unwrap(),
            lc631_runtime::product_correspondence::DeferredReason::FullCostOwnerMissing
        );
        Snapshot {
            source_bundle: base.bundle_bytes().to_vec(),
            target_bundle: candidate.historical_report().bundle_bytes().to_vec(),
            raw_envelope: fixture.input.target.identity_envelope_bytes().to_vec(),
            k0: base.bits(),
            k: candidate.historical_report().bits(),
            baseline_binding: base.binding(),
            candidate_binding: candidate.historical_report().binding(),
        }
    })
}
pub fn owner_cuts() {
    use lc631_runtime::product_correspondence::NativeOwnerRefs;
    native::with_fixture(Options::default(), |f| {
        let d = expected::dictionary(expected::declarations(f.cases));
        let package = stage_b_copy_pack_package_v1(&d).unwrap();
        let profile = declare_cost_profile(
            ProfileSpec::copy_pack_tree_v1(package.as_inline().runtime),
            f.view,
        )
        .unwrap();
        let baseline =
            capture_baseline_current(&profile, &f.input, package.as_inline(), f.view).unwrap();
        let candidate =
            measure_candidate_current(&baseline, &f.input, package.as_inline(), f.view).unwrap();
        let o = f.input.owners;
        let e = f.equal_owners;
        let foreign = [
            NativeOwnerRefs {
                baseline_description: e.baseline_description,
                ..o
            },
            NativeOwnerRefs {
                target_description: e.target_description,
                ..o
            },
            NativeOwnerRefs {
                baseline_risk: e.baseline_risk,
                ..o
            },
            NativeOwnerRefs {
                baseline_responses: e.baseline_responses,
                ..o
            },
            NativeOwnerRefs {
                target_risk: e.target_risk,
                ..o
            },
            NativeOwnerRefs {
                target_responses: e.target_responses,
                ..o
            },
            NativeOwnerRefs {
                tl_root: e.tl_root,
                ..o
            },
            NativeOwnerRefs {
                tl_candidate: e.tl_candidate,
                ..o
            },
            NativeOwnerRefs {
                tl_reduction: e.tl_reduction,
                ..o
            },
        ];
        for ports in foreign {
            let input = NativeProductInput {
                plan: f.input.plan,
                baseline: f.input.baseline,
                target: f.input.target,
                owners: ports,
            };
            assert!(matches!(
                candidate.with_current(&baseline, &input, f.view, |_| ()),
                Err(CostError::ForeignOwner
                    | CostError::CorrespondenceMismatch
                    | CostError::StaleBaseline)
            ));
        }
        assert!(matches!(
            candidate.with_current(&baseline, &f.equal_plan, f.view, |_| ()),
            Err(CostError::ForeignOwner
                | CostError::CorrespondenceMismatch
                | CostError::StaleBaseline)
        ));
        let equal_baseline =
            capture_baseline_current(&profile, &f.input, package.as_inline(), f.view).unwrap();
        assert_eq!(
            equal_baseline.historical_report().bundle_bytes(),
            baseline.historical_report().bundle_bytes()
        );
        assert_eq!(
            equal_baseline.historical_report().bits(),
            baseline.historical_report().bits()
        );
        assert!(matches!(
            candidate.with_current(&equal_baseline, &f.input, f.view, |_| ()),
            Err(CostError::ForeignOwner | CostError::StaleBaseline)
        ));
        candidate
            .with_current(&baseline, &f.input, f.view, |_| ())
            .unwrap();
    });
}
pub use declarations::dictionary_cuts;
pub use lifecycle::{cancellation, expiry, foreign_and_budget, profile_and_inverse};
pub use metadata::metadata_cuts;

pub fn original_product_connection(unbound: bool) {
    use lc631_analysis::creativity_measurement::{
        formula::{
            CoefficientSet, FormulaBinding, FormulaProfile, OriginalFormula, ScaleParameters,
        },
        ComponentMetric as M, Rational,
    };
    use lc631_runtime::product_cost::{
        capture_original_product_profile_current, evaluate_original_product_current,
        measure_original_product_pair_current, original_product_compression_definition,
        original_product_description_definition, original_product_exact_preservation_definition,
        OriginalProductError, OriginalProductObservers, OriginalProductState,
    };
    native::with_fixture(
        Options {
            use_unbound_score_identity: unbound,
            ..Options::default()
        },
        |f| {
            let dictionary = expected::dictionary(expected::declarations(f.cases));
            let package =
                lc631_runtime::product_cost::prepare_copy_pack_current(&f.input, f.view).unwrap();
            let same_baseline =
                lc631_runtime::product_cost::prepare_copy_pack_current(&f.second, f.view).unwrap();
            assert_eq!(package.as_inline().dictionary, dictionary);
            assert_eq!(
                package.as_inline().dictionary,
                same_baseline.as_inline().dictionary
            );
            assert_eq!(
                package.as_inline().adapter,
                same_baseline.as_inline().adapter
            );
            let encoding = declare_cost_profile(
                ProfileSpec::copy_pack_tree_v1(package.as_inline().runtime),
                f.view,
            )
            .unwrap();
            let baseline =
                capture_baseline_current(&encoding, &f.input, package.as_inline(), f.view).unwrap();
            let changed =
                measure_candidate_current(&baseline, &f.input, package.as_inline(), f.view)
                    .unwrap();
            let preserved =
                measure_candidate_current(&baseline, &f.second, package.as_inline(), f.view)
                    .unwrap();
            let risk = f.input.owners.baseline_risk.historical_report();
            let binding = FormulaBinding {
                comparison_scope: risk.binding.scope,
                baseline_revision: risk.binding.baseline,
                baseline_candidate: risk.binding.candidate,
                encoding_revision: encoding.digest(),
                tl_reduction_policy: f.input.owners.tl_root.digest(),
            };
            let definitions = [
                (
                    M::DescriptionBits,
                    original_product_description_definition(encoding.digest()),
                ),
                (
                    M::Compression,
                    original_product_compression_definition(encoding.digest()),
                ),
                (M::CounterexampleRisk, risk.definition),
            ];
            let make_profile = |binding, bits| {
                let one = || Rational::from_integer(1.into());
                FormulaProfile::checked(
                    binding,
                    CoefficientSet {
                        f1: std::array::from_fn(|_| one()),
                        f2: std::array::from_fn(|_| one()),
                        structural: std::array::from_fn(|_| one()),
                        reorganization: std::array::from_fn(|_| one()),
                        utility: std::array::from_fn(|_| one()),
                    },
                    ScaleParameters {
                        baseline_bits: Rational::from_integer(bits),
                        sigma_bits: one(),
                        match_scale_bits: one(),
                    },
                    &definitions,
                    32,
                )
                .unwrap()
            };
            let profile = make_profile(binding, baseline.historical_report().bits().into());
            let observers = OriginalProductObservers::default();
            if unbound {
                for formula in [OriginalFormula::F1V1, OriginalFormula::F2V1] {
                    assert!(matches!(
                        evaluate_original_product_current(
                            &baseline, &preserved, &f.second, &profile, formula, &observers, f.view
                        ),
                        Err(OriginalProductError::SubjectMismatch)
                    ));
                }
                return;
            }
            for formula in [OriginalFormula::F1V1, OriginalFormula::F2V1] {
                assert!(matches!(
                    evaluate_original_product_current(
                        &baseline, &changed, &f.input, &profile, formula, &observers, f.view
                    )
                    .unwrap(),
                    OriginalProductState::PreservationBlocked(_)
                ));
                let OriginalProductState::MissingMetrics(metrics) =
                    evaluate_original_product_current(
                        &baseline, &preserved, &f.second, &profile, formula, &observers, f.view,
                    )
                    .unwrap()
                else {
                    panic!("same finite tuple should keep only unobserved formula leaves pending")
                };
                assert!(!metrics.contains(&M::DescriptionBits));
                assert!(!metrics.contains(&M::CounterexampleRisk));
                assert_eq!(
                    metrics.len(),
                    if formula == OriginalFormula::F1V1 {
                        4
                    } else {
                        16
                    }
                );
            }
            let one = || Rational::from_integer(1.into());
            let captured = capture_original_product_profile_current(
                &baseline,
                CoefficientSet {
                    f1: std::array::from_fn(|_| one()),
                    f2: std::array::from_fn(|_| one()),
                    structural: std::array::from_fn(|_| one()),
                    reorganization: std::array::from_fn(|_| one()),
                    utility: std::array::from_fn(|_| one()),
                },
                one(),
                one(),
                &definitions,
                32,
                f.view,
            )
            .unwrap();
            assert_eq!(captured.digest(), profile.digest());
            let pair = measure_original_product_pair_current(
                &baseline,
                &f.second,
                package.as_inline(),
                &captured,
                &observers,
                None,
                f.view,
            )
            .unwrap();
            assert!(matches!(pair.f1, OriginalProductState::MissingMetrics(ref m) if m.len() == 4));
            assert!(
                matches!(pair.f2, OriginalProductState::MissingMetrics(ref m) if m.len() == 16)
            );
            let mut exact_definitions = definitions.to_vec();
            exact_definitions.push((
                M::Preserve,
                original_product_exact_preservation_definition(encoding.digest()),
            ));
            let exact = capture_original_product_profile_current(
                &baseline,
                CoefficientSet {
                    f1: std::array::from_fn(|_| one()),
                    f2: std::array::from_fn(|_| one()),
                    structural: std::array::from_fn(|_| one()),
                    reorganization: std::array::from_fn(|_| one()),
                    utility: std::array::from_fn(|_| one()),
                },
                one(),
                one(),
                &exact_definitions,
                32,
                f.view,
            )
            .unwrap();
            let outcome = evaluate_original_product_current(
                &baseline,
                &preserved,
                &f.second,
                &exact,
                OriginalFormula::F2V1,
                &observers,
                f.view,
            )
            .unwrap();
            assert!(
                matches!(outcome, OriginalProductState::MissingMetrics(ref m) if m.len() == 15 && !m.contains(&M::Preserve))
            );
            let wrong = make_profile(binding, (baseline.historical_report().bits() + 1).into());
            assert!(matches!(
                evaluate_original_product_current(
                    &baseline,
                    &preserved,
                    &f.second,
                    &wrong,
                    OriginalFormula::F1V1,
                    &observers,
                    f.view
                ),
                Err(OriginalProductError::ProfileMismatch)
            ));
            assert!(matches!(
                evaluate_original_product_current(
                    &baseline,
                    &preserved,
                    &f.input,
                    &profile,
                    OriginalFormula::F2V1,
                    &observers,
                    f.view
                ),
                Err(OriginalProductError::Cost(CostError::ForeignOwner))
            ));
            f.cancellation.cancel();
            assert!(evaluate_original_product_current(
                &baseline,
                &preserved,
                &f.second,
                &profile,
                OriginalFormula::F2V1,
                &observers,
                f.view
            )
            .is_err());
        },
    );
}
