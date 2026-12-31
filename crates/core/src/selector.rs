//! The seam for reads that are authorized by the objects they select: a get, list, watch or deletecollection is
//! allowed when no forbid applies to an object it selects and some permit holds for each. Deciding that takes a
//! solver, which the engine does not have; the caller gives the engine a [`SelectorCheck`].

use std::future::Future;

use crate::cedar_adapter::{Residuals, Schema};
use crate::k8s_authorizer::{EmptyWildcardStringSelector, Selector, StarWildcardStringSelector};

/// A read whose answer depends on the objects it selects.
pub struct OpenRead<'a> {
    /// The policies that do not fold for the read, over the unknown object.
    pub residuals: Residuals,
    pub selection: Selection<'a>,
}

/// What the read selects: the name and namespace of the request, and requirements on the paths of the object.
#[derive(Clone, Copy, Debug)]
pub struct Selection<'a> {
    pub field_selector: Option<&'a Vec<Selector>>,
    pub label_selector: Option<&'a Vec<Selector>>,
    /// The version of the request; the field selectors are on the object in that version.
    pub api_version: &'a StarWildcardStringSelector,
    /// The resource is namespaced, or it is not known whether it is.
    pub namespace_scoped: bool,
    /// The name and the namespace of the request: what the selected objects have in their metadata.
    pub name: &'a EmptyWildcardStringSelector,
    pub namespace: &'a EmptyWildcardStringSelector,
}

/// The answer to one question about the objects of a read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryAnswer {
    /// It holds for every selected object.
    Holds,
    /// It fails for some selected object.
    Fails,
    /// The permit question only: no permit holds for any selected object (it fails for each of them).
    Never,
    /// No answer: an error, a timeout, no solver. Never allows a read.
    NoAnswer,
}

pub trait SelectorCheck: Send + Sync {
    /// The two answers about the objects the read selects, `(forbid, permit)`: no forbid residual applies to any of
    /// them (or errors on one), and some permit residual holds for each. The permit question is asked only when the
    /// forbid one holds; it is `NoAnswer` otherwise. A permit answer that fails is `Never` when no permit residual
    /// holds for any selected object, and `Fails` when one may hold for some of them (or that is not known).
    fn all_selected_authorized(
        &self,
        schema: &Schema,
        open: OpenRead<'_>,
    ) -> impl Future<Output = (QueryAnswer, QueryAnswer)> + Send;
}
