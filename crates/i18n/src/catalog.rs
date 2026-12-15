//! Embedded Fluent message catalogs and AST inspection helpers.

use std::collections::{BTreeMap, BTreeSet};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser;

use crate::locale::Locale;

const EN_FTL: &str = include_str!("../locales/en.ftl");
const ES_FTL: &str = include_str!("../locales/es.ftl");

/// Errors produced while loading or validating a Fluent catalog.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Failed to parse the Fluent source text.
    #[error("failed to parse Fluent catalog for locale `{locale}`: {details}")]
    Parse { locale: Locale, details: String },
    /// Failed to add resource to bundle (e.g. duplicate message identifiers).
    #[error("failed to load Fluent resource for locale `{locale}`: {details}")]
    Bundle { locale: Locale, details: String },
}

/// Returns the raw `.ftl` source string embedded for `locale`.
pub const fn raw_catalog(locale: Locale) -> &'static str {
    match locale {
        Locale::En => EN_FTL,
        Locale::Es => ES_FTL,
    }
}

/// A compiled, thread-safe Fluent bundle for one locale.
pub struct Catalog {
    locale: Locale,
    bundle: FluentBundle<FluentResource>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Catalog")
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

impl Catalog {
    /// Loads the embedded catalog for `locale`.
    pub fn load_embedded(locale: Locale) -> Result<Self, CatalogError> {
        Self::from_ftl(locale, raw_catalog(locale))
    }

    /// Parses and compiles a Fluent catalog from raw `.ftl` text.
    pub fn from_ftl(locale: Locale, source: &str) -> Result<Self, CatalogError> {
        let resource = FluentResource::try_new(source.to_owned()).map_err(|(_, errs)| {
            let details = errs
                .into_iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            CatalogError::Parse { locale, details }
        })?;

        let mut bundle = FluentBundle::new_concurrent(vec![locale.language_id()]);
        // Disable Unicode bidi isolation marks around interpolated placeholders
        // so terminal labels, numbers, and tests receive clean UTF-8 strings.
        bundle.set_use_isolating(false);

        bundle.add_resource(resource).map_err(|errs| {
            let details = errs
                .into_iter()
                .map(|e| format!("{e:?}"))
                .collect::<Vec<_>>()
                .join("; ");
            CatalogError::Bundle { locale, details }
        })?;

        Ok(Self { locale, bundle })
    }

    /// Returns the locale associated with this catalog.
    pub const fn locale(&self) -> Locale {
        self.locale
    }

    /// Formats `key` with optional arguments, returning `None` if the key does not exist.
    pub fn format<'a>(&self, key: &str, args: Option<&FluentArgs<'a>>) -> Option<String> {
        let msg = self.bundle.get_message(key)?;
        let pattern = msg.value()?;
        let mut errors = Vec::new();
        let value = self.bundle.format_pattern(pattern, args, &mut errors);
        Some(value.into_owned())
    }

    /// Returns `true` if `key` is defined in this catalog.
    pub fn contains_key(&self, key: &str) -> bool {
        self.bundle.has_message(key)
    }
}

/// Extracts all message keys and their referenced `$variable` placeholder names
/// from a Fluent `.ftl` source string.
pub fn inspect_catalog_schema(
    locale: Locale,
    source: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>, CatalogError> {
    let ast = parser::parse(source).map_err(|(_, errs)| {
        let details = errs
            .into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        CatalogError::Parse { locale, details }
    })?;

    let mut schema = BTreeMap::new();
    for entry in ast.body {
        if let Entry::Message(msg) = entry {
            let mut vars = BTreeSet::new();
            if let Some(pattern) = &msg.value {
                collect_pattern_vars(pattern, &mut vars);
            }
            for attr in &msg.attributes {
                collect_pattern_vars(&attr.value, &mut vars);
            }
            schema.insert(msg.id.name.to_owned(), vars);
        }
    }
    Ok(schema)
}

fn collect_pattern_vars(pattern: &Pattern<&str>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            collect_expression_vars(expression, out);
        }
    }
}

fn collect_expression_vars(expr: &Expression<&str>, out: &mut BTreeSet<String>) {
    match expr {
        Expression::Select { selector, variants } => {
            collect_inline_vars(selector, out);
            for variant in variants {
                collect_pattern_vars(&variant.value, out);
            }
        }
        Expression::Inline(inline) => collect_inline_vars(inline, out),
    }
}

fn collect_inline_vars(expr: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match expr {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        InlineExpression::FunctionReference { arguments, .. }
        | InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => {
            for arg in &arguments.positional {
                collect_inline_vars(arg, out);
            }
            for named in &arguments.named {
                collect_inline_vars(&named.value, out);
            }
        }
        InlineExpression::Placeable { expression } => {
            collect_expression_vars(expression, out);
        }
        _ => {}
    }
}

/// Converts owned argument pairs into `FluentArgs`.
pub fn build_fluent_args<'a>(pairs: &'a [(&'static str, String)]) -> FluentArgs<'a> {
    let mut args = FluentArgs::with_capacity(pairs.len());
    for (k, v) in pairs {
        args.set(*k, FluentValue::from(v.as_str()));
    }
    args
}
