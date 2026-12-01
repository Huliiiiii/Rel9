use crate::query::{
    ast::Join,
    relation::{Relation, RelationId},
};

#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    pub relation: &'a Relation,
    pub alias: usize,
}

pub(super) struct BoundJoin<'a> {
    pub join: &'a Join,
    pub binding: Binding<'a>,
}

#[derive(Default)]
pub(super) struct Scope<'a> {
    pub parent: Option<&'a Scope<'a>>,
    pub bindings: &'a [Binding<'a>],
    pub joins: &'a [BoundJoin<'a>],
}

impl Scope<'_> {
    pub fn resolve(&self, relation_id: RelationId) -> Option<Binding<'_>> {
        self.joins
            .iter()
            .rev()
            .map(|join| &join.binding)
            .chain(self.bindings.iter().rev())
            .find(|binding| binding.relation.id == relation_id)
            .copied()
            .or_else(|| self.parent.and_then(|parent| parent.resolve(relation_id)))
    }
}
