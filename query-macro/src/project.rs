use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{ExprPath, ExprStruct};

pub(crate) fn expand(input: ExprStruct) -> syn::Result<TokenStream> {
    if let Some(rest) = input.dot2_token {
        return Err(syn::Error::new_spanned(
            rest,
            "struct update is not supported",
        ));
    }

    let path = ExprPath {
        attrs: Vec::new(),
        qself: input.qself,
        path: input.path,
    };
    let mut expressions = Vec::new();
    let mut bindings = Vec::new();
    let mut fields = Vec::new();

    for (index, field) in input.fields.into_iter().enumerate() {
        if let Some(attribute) = field.attrs.first() {
            return Err(syn::Error::new_spanned(
                attribute,
                "field attributes are not supported",
            ));
        }

        let binding = format_ident!("__rel9_{index}", span = Span::mixed_site());
        let member = field.member;
        let expression = field.expr;
        expressions.push(expression);
        bindings.push(binding.clone());
        fields.push(quote!(#member: #binding));
    }

    Ok(quote! {
        ::rel9::query::ProjectionExt::map_value((#(#expressions,)*), |(#(#bindings,)*)| #path { #(#fields,)* })
    })
}
