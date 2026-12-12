//! OAuth scopes of this feature. Register them in the identity provider; part of the API contract.

use crate::hosting::auth::Scope;

pub struct ExampleItemsRead;

impl Scope for ExampleItemsRead {
    const NAME: &'static str = "example-items.read";
}

pub struct ExampleItemsWrite;

impl Scope for ExampleItemsWrite {
    const NAME: &'static str = "example-items.write";
}
