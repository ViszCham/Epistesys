//! Finite paid tree programs. Description length is not truth or authority.
#![forbid(unsafe_code)]
mod codec;
mod given_context;
mod given_product;
use given_context::given_context_definition;
pub use given_context::GivenMutableContext;
pub use given_product::{
    evaluate_given_product, GivenMigrationGraph, GivenProductSpec, MigrationEdge,
    ProductExpression, ProductWeights,
};
pub(super) mod execution;
mod inverse;
mod machine;
mod native;
mod original_formula;
pub use original_formula::{
    capture_original_product_profile_current, evaluate_original_product_current,
    evaluate_original_product_with_artifact_current, measure_original_product_pair_current,
    original_product_candidate_binding, original_product_circuit_design_definition,
    original_product_compression_definition, original_product_cross_domain_bridge_definition,
    original_product_description_definition, original_product_exact_preservation_definition,
    original_product_fixed_framework_definition, original_product_given_bridge_definition,
    original_product_given_coverage_definition, original_product_given_knownness_definition,
    original_product_given_legacy_definition, original_product_given_rebind_definition,
    original_product_given_redundancy_definition, original_product_given_reframe_definition,
    original_product_given_solve_definition, original_product_given_transfer_definition,
    original_product_optional_boolean_definition, GivenBooleanBridge, GivenConstructionArchive,
    GivenCoverageGoal, OriginalArtifactObserver, OriginalProductError, OriginalProductObservers,
    OriginalProductPair, OriginalProductPairObservation, OriginalProductState,
};
mod profile;
mod programs;
mod report;
pub(super) mod term;
mod types;
pub use execution::{execute_reported, OwnedExecutableBundleCost};
pub use inverse::{
    execute_inverse, ExecutionControls, FixedBootstrap, IsolatedReconstruction, TargetBundleView,
};
use lc631_substrate::resource::{
    ResourceAmount, ResourceClaim, ResourceKind, ResourceRequest, ResourceReservationView,
};
pub(super) use lc631_substrate::semantic_term::Term;
pub use native::{
    capture_baseline_current, measure_candidate_current, prepare_copy_pack_current,
    CurrentCostObservation, MeaningCorrespondence, NativeIdentityAdmissionCost, NativeProductInput,
    OwnedSemanticProductBaseline, OwnedSemanticProductCost,
};
pub use profile::{declare_cost_profile, DeclaredCostProfile};
pub use programs::stage_b_copy_pack_package_v1;
pub use report::*;
use sha2::{Digest, Sha256};
pub use types::*;
pub(super) fn claim<'v>(
    view: &'v ResourceReservationView<'_>,
    bytes: u64,
) -> Result<ResourceClaim<'v>, CostError> {
    view.check()?;
    Ok(view.claim_resources(&[ResourceRequest::new(
        ResourceKind::Ram,
        ResourceAmount::checked(bytes)?,
    )])?)
}
