//! The seam for reads that are authorized by their selectors: a list, watch or deletecollection is allowed when
//! every object its selectors select is authorized by the residual policies. Deciding that takes a solver, which
//! the engine does not have; the caller gives the engine a [`SelectorCheck`].

use std::future::Future;

use crate::cedar_adapter::{Residuals, Schema};
use crate::k8s_authorizer::{AuthorizerError, Selector, StarWildcardStringSelector};

/// A read whose answer depends on the objects it selects.
pub struct OpenRead<'a> {
    /// The policies that do not fold for the read, over the unknown object.
    pub residuals: Residuals,
    pub selection: Selection<'a>,
}

/// What the read selects: requirements on the paths of the object.
#[derive(Clone, Copy, Debug)]
pub struct Selection<'a> {
    pub field_selector: Option<&'a Vec<Selector>>,
    pub label_selector: Option<&'a Vec<Selector>>,
    /// The version of the request; the field selectors are on the object in that version.
    pub api_version: &'a StarWildcardStringSelector,
    /// The resource is namespaced, or it is not known whether it is.
    pub namespace_scoped: bool,
}

pub trait SelectorCheck: Send + Sync {
    /// Every object the selection holds for is authorized by the residuals.
    fn all_selected_authorized(
        &self,
        schema: &Schema,
        open: OpenRead<'_>,
    ) -> impl Future<Output = Result<bool, AuthorizerError>> + Send;
}
