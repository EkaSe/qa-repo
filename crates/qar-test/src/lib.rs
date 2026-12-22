//! Link a regular Rust test to a QAR case.
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{ItemFn, LitInt, parse_macro_input};

/// Declare a regular Rust test linked to a positive decimal QAR case ID.
///
/// The test name reported by the harness includes the case ID prefix. Run
/// `qar-junit-annotate` to copy the ID into a JUnit testcase property.
#[proc_macro_attribute]
pub fn qar_test(args: TokenStream, input: TokenStream) -> TokenStream {
    let id = parse_macro_input!(args as LitInt);
    let mut test = parse_macro_input!(input as ItemFn);
    let digits = id.to_string();
    if digits.starts_with('0') || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return syn::Error::new_spanned(
            id,
            "Expected a positive decimal QAR case ID without leading zeros",
        )
        .into_compile_error()
        .into();
    }
    if test.attrs.iter().any(|attr| attr.path().is_ident("test")) {
        return syn::Error::new_spanned(test.sig.ident, "Use qar_test in place of #[test]")
            .into_compile_error()
            .into();
    }
    test.sig.ident = format_ident!("qar_case_{}_{}", digits, test.sig.ident);
    quote!(#[test] #test).into()
}
