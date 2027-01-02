extern crate proc_macro;
use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, ToTokens};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use syn::{
    meta::ParseNestedMeta, parenthesized, Attribute, DeriveInput, LitStr, Result, Token, Type,
};

pub(crate) struct Catalyst {
    visibility: syn::Visibility,
    struct_name: Ident,
    complex_struct_name: Ident,
    generics: syn::Generics,
    attributes: Vec<TokenStream>,
    fields: syn::Fields,
    bind: String,
    /// Module path of the substrate, from the string form `bind = "module:Base"`;
    /// `None` for the ident form `bind = Base`.
    bind_module: Option<String>,
    /// Span of the `bind` value, for diagnostics of the same-crate scan.
    bind_span: Span,
    src: Option<String>,
    keep_field_attribute: bool,
    override_field_attributes: HashMap<String, Vec<TokenStream>>, // TODO handle no-std
    exclude_field_attributes: Vec<String>,
}

struct Field {
    attrs: Vec<Attribute>,
    attributes: Vec<TokenStream>,
    ident: Option<Ident>,
    ty: Type,
    nested: Option<Nested>,
}

/// A catalyst field that extends the substrate field of the same name.
/// The complex has one field with that name, and `ty` is the type of that field.
#[derive(Clone)]
struct Nested {
    /// The type the field has in the complex, `#[complex(conformation = ...)]`.
    ty: Type,
    /// The substrate field is a `Vec` of substrates, `#[complex(conformation = Vec<...>)]`.
    vec: bool,
}

impl Nested {
    /// Read `#[complex(conformation = ...)]`; a `Vec<...>` is one catalyst for each substrate.
    fn from_type(ty: Type) -> Nested {
        if let Type::Path(path) = &ty {
            if let Some(segment) = path.path.segments.last() {
                if segment.ident == "Vec" {
                    if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
                        if args.args.len() == 1 {
                            return Nested { ty, vec: true };
                        }
                    }
                }
            }
        }
        Nested { ty, vec: false }
    }
}

const CATALYST: &str = "catalyst";
const COMPLEX: &str = "complex";
const BIND: &str = "bind";
const SRC: &str = "src";
const NAME: &str = "name";
const CONFORMATION: &str = "conformation";
const ATTRIBUTE: &str = "attribute";
const OVERRIDE: &str = "override_field_attribute";
const KEEP_FIELD_ATTRIBUTE: &str = "keep_field_attribute";
const EXCLUDE_FIELD_ATTRIBUTES: &str = "exclude_field_attributes";

impl Catalyst {
    /// let catalyst bind the substrate and generate the token stream for complex
    pub fn to_token_stream(&self) -> Result<TokenStream> {
        let Catalyst {
            visibility,
            struct_name,
            complex_struct_name,
            generics,
            attributes,
            fields,
            bind,
            bind_module,
            bind_span,
            src,
            keep_field_attribute,
            override_field_attributes,
            exclude_field_attributes,
        } = self;

        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

        let substrate_name: Ident = {
            let lit = LitStr::new(bind, Span::call_site());
            lit.parse()?
        };

        // TODO refact
        let mut raw_complex_fields: Vec<Field> = Vec::new();
        let mut substrate_fields: Vec<Field> = Vec::new();
        let mut catalyst_fields: Vec<Field> = Vec::new();

        // Resolution order for the substrate's field layout:
        // 1. `src = "crate:/path"` attribute (explicit, cross-crate);
        // 2. the env var `<bind>` set by `expose()` in a downstream build.rs;
        // 3. same-crate self-scan of this crate's own `src/`.
        let raw_substrate_fields: syn::Fields = if let Some(src) = src {
            find_fields_from_src(src, bind)
        } else if let Ok(substrate_str) = std::env::var(bind) {
            syn_serde::json::from_str(&substrate_str).unwrap()
        } else {
            find_fields_in_self_crate(bind, bind_module.as_deref(), *bind_span)?
        };

        for field in fields.iter() {
            catalyst_fields.push(Field::from_cat_ast(field.clone())?);
        }

        for field in raw_substrate_fields.into_iter() {
            let mut complex_field = Field::from_ast(field.clone());
            if let Some(nested) = catalyst_fields
                .iter()
                .find(|f| f.ident == complex_field.ident)
                .and_then(|f| f.nested.clone())
            {
                complex_field.ty = nested.ty.clone();
                complex_field.nested = Some(nested);
            }
            let mut substrate_field = Field::from_ast(field);
            substrate_field.nested = complex_field.nested.clone();
            raw_complex_fields.push(complex_field);
            substrate_fields.push(substrate_field);
        }

        for field in catalyst_fields.iter() {
            if let Some(ident) = field.nested.as_ref().and(field.ident.as_ref()) {
                if !substrate_fields
                    .iter()
                    .any(|f| f.ident.as_ref() == Some(ident))
                {
                    return Err(syn::Error::new(
                        ident.span(),
                        format!(
                            "`{ident}` has `#[complex(conformation = ...)]`, but it is not a field of the substrate"
                        ),
                    ));
                }
            } else {
                raw_complex_fields.push(Field::from_cat_ast_field(field));
            }
        }

        #[cfg(feature = "unsafe")]
        let complex_ident = Ident::new("complex", Span::call_site());
        #[cfg(feature = "unsafe")]
        let catalyst_ident = Ident::new("catalyst", Span::call_site());

        #[cfg(feature = "unsafe")]
        let catalyst_ptr_read_fields = catalyst_fields
            .iter()
            .map(|f| f.to_ptr_read_stream(&complex_ident))
            .collect::<Result<Vec<_>>>()?;

        #[cfg(feature = "unsafe")]
        let substrate_ptr_read_fields = substrate_fields
            .iter()
            .map(|f| f.to_ptr_read_arg_stream(&complex_ident))
            .collect::<Result<Vec<_>>>()?;

        // decouple: split each nested complex before the two structs are built
        #[cfg(feature = "unsafe")]
        let decouple_nested = raw_complex_fields
            .iter()
            .filter_map(|f| {
                let ident = &f.ident;
                f.to_decouple_stream(quote! { core::ptr::read(&#complex_ident.#ident) })
            })
            .collect::<Vec<_>>();

        // bind: a substrate field, joined with its nested catalyst if it has one
        #[cfg(feature = "unsafe")]
        let substrate_bind_fields = substrate_fields
            .iter()
            .map(|f| {
                let ident = &f.ident;
                f.to_bind_stream(quote! { core::ptr::read(&#catalyst_ident.#ident) })
            })
            .collect::<Vec<_>>();

        #[cfg(feature = "unsafe")]
        let catalyst_bind_ptr_read_fields = catalyst_fields
            .iter()
            .filter(|f| f.nested.is_none())
            .map(|f| f.to_ptr_read_stream(&catalyst_ident))
            .collect::<Result<Vec<_>>>()?;

        let complex_fields = raw_complex_fields
            .iter()
            .map(|f| {
                f.to_token_stream(
                    *keep_field_attribute,
                    override_field_attributes,
                    exclude_field_attributes,
                )
            })
            .collect::<Result<Vec<_>>>()?;

        #[cfg(not(feature = "unsafe"))]
        let unpack_complex_fields = raw_complex_fields
            .iter()
            .map(|f| f.to_unpack_stream())
            .collect::<Result<Vec<_>>>()?;
        // bind: join each nested catalyst with its substrate
        #[cfg(not(feature = "unsafe"))]
        let bind_complex_fields = raw_complex_fields
            .iter()
            .map(|f| {
                let binding = f.catalyst_binding();
                f.to_bind_stream(quote! { #binding })
            })
            .collect::<Vec<_>>();
        // decouple: split each nested complex before the two structs are built
        #[cfg(not(feature = "unsafe"))]
        let decouple_nested = raw_complex_fields
            .iter()
            .filter_map(|f| {
                let ident = &f.ident;
                f.to_decouple_stream(quote! { #ident })
            })
            .collect::<Vec<_>>();
        #[cfg(not(feature = "unsafe"))]
        let catalyst_fields = catalyst_fields
            .iter()
            .map(|f| f.to_catalyst_stream())
            .collect::<Vec<_>>();

        let substrate_fields = substrate_fields
            .iter()
            .map(|f| f.to_unpack_stream())
            .collect::<Result<Vec<_>>>()?;

        let mapped_attributes = attributes
            .iter()
            .map(|a| {
                quote! {
                    #[#a]
                }
            })
            .collect::<Vec<_>>();

        let catalyst_impl = {
            #[cfg(feature = "unsafe")]
            quote! {
                #[automatically_derived]
                impl #impl_generics struct_patch::traits::Catalyst < #substrate_name, #complex_struct_name #ty_generics >  for #struct_name #ty_generics #where_clause {
                    fn bind(self, s: #substrate_name) -> #complex_struct_name #ty_generics {
                        let (
                            #(#substrate_fields)*
                        ) = s.__substrate_unpack();
                        let catalyst = core::mem::ManuallyDrop::new(self);
                        unsafe {
                            #complex_struct_name {
                                #(#substrate_bind_fields)*
                                #(#catalyst_bind_ptr_read_fields)*
                            }
                        }
                    }
                }
            }
            #[cfg(not(feature = "unsafe"))]
            quote! {
                #[automatically_derived]
                impl #impl_generics struct_patch::traits::Catalyst < #substrate_name, #complex_struct_name #ty_generics >  for #struct_name #ty_generics #where_clause {
                    fn bind(self, s: #substrate_name) -> #complex_struct_name #ty_generics {
                        let (
                            #(#substrate_fields)*
                        ) = s.__substrate_unpack();
                        let #struct_name {
                            #(#catalyst_fields)*
                        } = self;
                        #complex_struct_name {
                            #(#bind_complex_fields)*
                        }
                    }
                }
            }
        };

        let decouple_impl = {
            #[cfg(feature = "unsafe")]
            quote! {
                #[automatically_derived]
                impl #impl_generics struct_patch::traits::Complex < #struct_name #ty_generics, #substrate_name >  for #complex_struct_name #ty_generics #where_clause {
                    fn decouple(self) -> (#struct_name #ty_generics, #substrate_name) {
                        let complex = core::mem::ManuallyDrop::new(self);
                        unsafe {
                            #(#decouple_nested)*
                            (
                                #struct_name {
                                    #(#catalyst_ptr_read_fields)*
                                },
                                #substrate_name::__substrate_new(
                                    #(#substrate_ptr_read_fields)*
                                )
                            )
                        }
                    }
                }
            }
            #[cfg(not(feature = "unsafe"))]
            quote! {
                #[automatically_derived]
                impl #impl_generics struct_patch::traits::Complex < #struct_name #ty_generics, #substrate_name >  for #complex_struct_name #ty_generics #where_clause {
                    fn decouple(self) -> (#struct_name #ty_generics, #substrate_name) {
                        let #complex_struct_name {
                            #(#unpack_complex_fields)*
                        } = self;
                        #(#decouple_nested)*
                        (
                            #struct_name {
                                #(#catalyst_fields)*
                            },
                            #substrate_name::__substrate_new(
                                #(#substrate_fields)*
                            )
                        )
                    }
                }
            }
        };

        let complex_impl = quote! {
            #(#mapped_attributes)*
            #visibility struct #complex_struct_name #generics #where_clause {
                #(#complex_fields)*
            }

            #decouple_impl
        };

        Ok(quote! {
            #catalyst_impl
            #complex_impl
        })
    }
    /// Parse the Catalyst struct
    pub fn from_ast(
        DeriveInput {
            ident,
            data,
            generics,
            attrs,
            vis,
        }: syn::DeriveInput,
    ) -> Result<Catalyst> {
        let fields = if let syn::Data::Struct(syn::DataStruct { fields, .. }) = data {
            fields
        } else {
            return Err(syn::Error::new(
                ident.span(),
                "Catalyst derive only use for struct",
            ));
        };
        let mut name = None;
        let mut attributes = vec![];
        let mut bind = String::new();
        let mut bind_module: Option<String> = None;
        let mut bind_span = Span::call_site();
        let mut src: Option<String> = None;
        let mut keep_field_attribute = false;
        let mut override_field_attributes = HashMap::<String, Vec<TokenStream>>::new();
        let mut exclude_field_attributes = Vec::<String>::new();

        for attr in attrs {
            let attr_str = attr.path().to_string();
            if attr_str != CATALYST && attr_str != COMPLEX {
                continue;
            }

            if let syn::Meta::List(meta) = &attr.meta {
                if meta.tokens.is_empty() {
                    continue;
                }
            }

            attr.parse_nested_meta(|meta| {
                let path = meta.path.to_string();
                match path.as_str() {
                    NAME if attr_str == COMPLEX => {
                        // #[complex(name = "PatchStruct")]
                        if let Some(lit) = crate::get_lit_str(path, &meta)? {
                            if name.is_some() {
                                return Err(meta
                                    .error("The name attribute can't be defined more than once"));
                            }
                            name = Some(lit.parse()?);
                        }
                    }
                    ATTRIBUTE if attr_str == COMPLEX => {
                        // #[complex(attribute(derive(Deserialize)))]
                        let content;
                        parenthesized!(content in meta.input);
                        let attribute: TokenStream = content.parse()?;
                        attributes.push(attribute);
                    }
                    OVERRIDE if attr_str == COMPLEX => {
                        let content;
                        syn::parenthesized!(content in meta.input);

                        let key: LitStr = content.parse()?;
                        content.parse::<Token![,]>()?;

                        let tokens: TokenStream = content.parse()?;
                        override_field_attributes
                            .entry(key.value())
                            .or_default()
                            .push(tokens);
                    }
                    BIND if attr_str == CATALYST => {
                        // #[catalyst(bind = SubstrateStruct)]
                        // #[catalyst(bind = "module:SubstrateStruct")]
                        if let Some(target) = get_struct(&meta)? {
                            if bind.is_empty() {
                                bind = target.struct_name;
                                bind_module = target.module;
                                bind_span = target.span;
                            }
                        }
                    }
                    SRC if attr_str == CATALYST => {
                        // #[catalyst(src = "crate_name:/path/to/file.rs")]
                        if let Some(lit) = crate::get_lit_str(path, &meta)? {
                            src = Some(lit.value());
                        }
                    }
                    KEEP_FIELD_ATTRIBUTE if attr_str == CATALYST => {
                        // #[catalyst(keep_field_attribute)]
                        keep_field_attribute = true;
                    }
                    EXCLUDE_FIELD_ATTRIBUTES if attr_str == CATALYST => {
                        // #[catalyst(exclude_field_attributes = ["schemars", "other"])]
                        let value = meta.value()?;
                        let content;
                        syn::bracketed!(content in value);
                        while !content.is_empty() {
                            let lit: LitStr = content.parse()?;
                            exclude_field_attributes.push(lit.value());
                            if content.peek(Token![,]) {
                                content.parse::<Token![,]>()?;
                            }
                        }
                    }
                    _ => {
                        return Err(meta.error(format_args!(
                            "unknown catalyst/complex attribute `{}`",
                            path.replace(' ', "")
                        )));
                    }
                }
                Ok(())
            })?;
        }

        if bind.is_empty() {
            return Err(syn::Error::new(
                ident.span(),
                "No substrate for Catalyst, please specify with #[catalyst(bind = ...)]",
            ));
        }
        let complex_struct_name = name.unwrap_or({
            let ts = TokenStream::from_str(&format!("{ident}Complex")).unwrap();
            let lit = LitStr::new(&ts.to_string(), Span::call_site());
            lit.parse()?
        });

        Ok(Catalyst {
            visibility: vis,
            struct_name: ident,
            complex_struct_name,
            generics,
            attributes,
            fields,
            bind,
            bind_module,
            bind_span,
            src,
            keep_field_attribute,
            override_field_attributes,
            exclude_field_attributes,
        })
    }
}

fn find_fields_from_src(src: &str, struct_name: &str) -> syn::Fields {
    let (package_name, rel_path) = src
        .split_once(':')
        .expect("src attribute must be 'crate_name:/path/to/file.rs'");

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is not set");

    let meta = cargo_metadata::MetadataCommand::new()
        .manifest_path(std::path::Path::new(&manifest_dir).join("Cargo.toml"))
        .exec()
        .expect("cargo metadata failed");

    let package = meta
        .packages
        .iter()
        .find(|p| p.name == package_name)
        .unwrap_or_else(|| panic!("package `{}` not found in dependency graph", package_name));

    let pkg_dir = package
        .manifest_path
        .parent()
        .expect("manifest_path has no parent directory");

    let src_path = std::path::Path::new(pkg_dir.as_str()).join(rel_path.trim_start_matches('/'));

    let content = std::fs::read_to_string(&src_path)
        .unwrap_or_else(|e| panic!("cannot read `{}`: {}", src_path.display(), e));

    let ast: syn::File = syn::parse_str(&content).expect("failed to parse source file");

    ast.items
        .iter()
        .find_map(|item| {
            if let syn::Item::Struct(s) = item {
                if s.ident == struct_name {
                    return Some(s.fields.clone());
                }
            }
            None
        })
        .unwrap_or_else(|| panic!("struct `{}` not found in source file", struct_name))
}

/// Scan this crate's own sources for the substrate struct `struct_name`: the
/// same-crate path that needs neither `build.rs` nor a `src` attribute.
///
/// `module` is the module path from the string form `bind = "module:Base"`;
/// when `Some`, only structs defined in that module are candidates.
fn find_fields_in_self_crate(
    struct_name: &str,
    module: Option<&str>,
    span: Span,
) -> syn::Result<syn::Fields> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").map_err(|_| {
        syn::Error::new(span, "CARGO_MANIFEST_DIR is not set; cannot scan this crate's sources")
    })?;
    let src_dir = Path::new(&manifest_dir).join("src");

    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files).map_err(|e| {
        syn::Error::new(span, format!("cannot scan `{}`: {}", src_dir.display(), e))
    })?;
    files.sort();

    // Every struct named `struct_name`, as (module path, definition), plus
    // every module path seen, for the not-found diagnostics below.
    let mut candidates: Vec<(String, syn::ItemStruct)> = Vec::new();
    let mut modules: Vec<String> = Vec::new();
    for file in &files {
        let content = std::fs::read_to_string(file).map_err(|e| {
            syn::Error::new(span, format!("cannot read `{}`: {}", file.display(), e))
        })?;
        // A file that does not parse cannot hold the substrate; skip it. A file
        // that is part of the module tree and really is broken is reported by
        // rustc itself.
        let Ok(ast) = syn::parse_file(&content) else {
            continue;
        };
        let module_path = module_path_of(file, &src_dir);
        collect_structs(&ast.items, &module_path, struct_name, &mut candidates, &mut modules);
    }

    // The string form narrows the candidates to one module; the ident form
    // keeps every struct of that name in the crate.
    let candidates: Vec<(String, syn::ItemStruct)> = match module {
        Some(wanted) => candidates
            .into_iter()
            .filter(|(path, _)| path == wanted)
            .collect(),
        None => candidates,
    };

    if candidates.is_empty() {
        return Err(syn::Error::new(span, match module {
            Some(wanted) if modules.iter().any(|seen| seen == wanted) => format!(
                "substrate `{struct_name}` is not defined in module `{wanted}` of this crate"
            ),
            Some(wanted) => format!("module `{wanted}` is not defined in this crate"),
            None => format!(
                "substrate `{struct_name}` is not defined in this crate's sources; \
                 a substrate from another crate must be exposed in build.rs, \
                 or named with #[catalyst(src = \"crate:/path/to/file.rs\")]"
            ),
        }));
    }

    // With the ident form the name may match more than one struct; a unique
    // `#[derive(Substrate)]` among the candidates picks the one.
    let chosen = if candidates.len() == 1 {
        candidates.into_iter().next().expect("non-empty")
    } else {
        let deriving: Vec<syn::ItemStruct> = candidates
            .iter()
            .map(|(_, s)| s)
            .filter(|s| derives_substrate(&s.attrs))
            .cloned()
            .collect();
        if deriving.len() == 1 {
            let (_, substrate) = deriving.into_iter().next().expect("checked above");
            return Ok(substrate.fields);
        }
        let mut paths: Vec<&str> = candidates
            .iter()
            .map(|(path, _)| path.as_str())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        let found = paths
            .iter()
            .map(|path| if path.is_empty() { "crate root" } else { path })
            .map(|path| format!("`{path}`"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(if deriving.is_empty() {
            syn::Error::new(
                span,
                format!(
                    "none of the {} structs named `{struct_name}` in this crate derive `Substrate` (found in modules {found}); \
                     `bind` and `decouple` need the `__substrate_new` / `__substrate_unpack` functions the derive generates",
                    candidates.len()
                ),
            )
        } else {
            syn::Error::new(
                span,
                format!(
                    "ambiguous substrate `{struct_name}`: structs deriving `Substrate` were found in modules {found}; \
                     disambiguate with #[catalyst(bind = \"module:{struct_name}\")]"
                ),
            )
        });
    };

    // `bind` and `decouple` call the `__substrate_new` / `__substrate_unpack`
    // functions the `Substrate` derive generates, so the substrate must carry it.
    let (_, substrate) = chosen;
    if !derives_substrate(&substrate.attrs) {
        return Err(syn::Error::new(
            substrate.ident.span(),
            format!(
                "substrate `{struct_name}` must derive `Substrate` for Catalyst to bind its fields"
            ),
        ));
    }

    Ok(substrate.fields)
}

/// Collect every `*.rs` file under `dir`, recursively, skipping `target/`.
fn collect_rs_files(dir: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().map(|name| name == "target").unwrap_or(false) {
                continue;
            }
            collect_rs_files(&path, files)?;
        } else if path.extension().map(|ext| ext == "rs").unwrap_or(false) {
            files.push(path);
        }
    }
    Ok(())
}

/// Derive a file's module path from its location under `src/`, following the
/// standard rustc convention: `src/lib.rs` and `src/main.rs` are the crate
/// root, `src/foo.rs` and `src/foo/mod.rs` are module `foo`, and
/// `src/foo/bar.rs` is module `foo::bar`.
fn module_path_of(file: &Path, src_dir: &Path) -> String {
    let rel = file.strip_prefix(src_dir).unwrap_or(file);
    let mut parts: Vec<String> = rel
        .parent()
        .into_iter()
        .flat_map(|parent| parent.components())
        .filter_map(|component| match component {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    // `mod.rs`, `lib.rs` and `main.rs` take no name of their own; any other
    // file name (`foo.rs`) is the module name.
    if let Some(stem) = rel.file_stem() {
        let stem = stem.to_string_lossy();
        if !matches!(stem.as_ref(), "mod" | "lib" | "main") {
            parts.push(stem.into_owned());
        }
    }
    parts.join("::")
}

/// Gather every struct named `struct_name` from `items`, recursing into inline
/// `mod` blocks so a struct in `mod config { ... }` is found under its full
/// module path. Records every module path visited, for diagnostics.
fn collect_structs(
    items: &[syn::Item],
    module_path: &str,
    struct_name: &str,
    candidates: &mut Vec<(String, syn::ItemStruct)>,
    modules: &mut Vec<String>,
) {
    if !modules.iter().any(|seen| seen == module_path) {
        modules.push(module_path.to_owned());
    }
    for item in items {
        match item {
            syn::Item::Struct(s) if s.ident == struct_name => {
                candidates.push((module_path.to_owned(), s.clone()));
            }
            syn::Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    let nested = if module_path.is_empty() {
                        m.ident.to_string()
                    } else {
                        format!("{module_path}::{}", m.ident)
                    };
                    collect_structs(inner, &nested, struct_name, candidates, modules);
                }
            }
            _ => {}
        }
    }
}

/// Whether a struct carries `#[derive(... Substrate ...)]`; the derive path is
/// matched by its last segment, so both `Substrate` and `struct_patch::Substrate`
/// are accepted.
fn derives_substrate(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("derive") {
            return false;
        }
        attr.parse_args_with(|input: syn::parse::ParseBuffer| {
            let paths =
                syn::punctuated::Punctuated::<syn::Path, Token![,]>::parse_terminated(input)?;
            Ok(paths.into_iter().any(|path| {
                path.segments
                    .last()
                    .map(|seg| seg.ident == "Substrate")
                    .unwrap_or(false)
            }))
        })
        .unwrap_or(false)
    })
}

impl Field {
    /// Generate the token stream for the Complex struct fields
    pub fn to_token_stream(
        &self,
        keep_field_attribute: bool,
        override_field_attributes: &HashMap<String, Vec<TokenStream>>,
        exclude_field_attributes: &[String],
    ) -> Result<TokenStream> {
        let Field {
            attrs,
            attributes,
            ident,
            ty,
            nested: _,
        } = self;

        if let Some(ident) = ident {
            // from override
            if let Some(attributes) = override_field_attributes.get(&ident.to_string()) {
                return Ok(quote! {
                    #( #[ #attributes ] )*
                    pub #ident: #ty,
                });
            }
        }

        if keep_field_attribute {
            if !attrs.is_empty() {
                // from substrate: filter out excluded attribute namespaces
                let filtered_attrs: Vec<&Attribute> = attrs
                    .iter()
                    .filter(|a| {
                        let path = a.path().to_token_stream().to_string();
                        !exclude_field_attributes.contains(&path)
                    })
                    .collect();
                Ok(quote! {
                    #( #filtered_attrs )*
                    pub #ident: #ty,
                })
            } else {
                // from catalyst
                Ok(quote! {
                    #( #[ #attributes ] )*
                    pub #ident: #ty,
                })
            }
        } else {
            Ok(quote! {
                pub #ident: #ty,
            })
        }
    }

    /// Generate the token stream for unpack Complex struct fields
    pub fn to_unpack_stream(&self) -> Result<TokenStream> {
        let ident = &self.ident;
        Ok(quote! {
            #ident,
        })
    }

    /// The name that holds the catalyst part of a nested field
    fn catalyst_binding(&self) -> Ident {
        let ident = self.ident.as_ref().expect("named field");
        Ident::new(&format!("__catalyst_{ident}"), Span::call_site())
    }

    /// A field of the Catalyst struct, as a pattern and as a struct literal
    #[cfg(not(feature = "unsafe"))]
    pub fn to_catalyst_stream(&self) -> TokenStream {
        let ident = &self.ident;
        if self.nested.is_some() {
            let binding = self.catalyst_binding();
            quote! { #ident: #binding, }
        } else {
            quote! { #ident, }
        }
    }

    /// A field of the Complex struct literal in `bind`.
    /// `catalyst` is the expression that gives the catalyst part of a nested field.
    pub fn to_bind_stream(&self, catalyst: TokenStream) -> TokenStream {
        let ident = &self.ident;
        match &self.nested {
            None => quote! { #ident, },
            Some(Nested { vec: false, .. }) => quote! {
                #ident: struct_patch::traits::Catalyst::bind(#catalyst, #ident),
            },
            Some(Nested { vec: true, .. }) => quote! {
                #ident: {
                    // No `Vec` is named here: the field types pin both collections,
                    // so this stays correct in a crate without the `alloc` prelude.
                    let catalysts = #catalyst;
                    assert_eq!(
                        catalysts.len(),
                        #ident.len(),
                        concat!("`", stringify!(#ident), "`: one catalyst for each substrate"),
                    );
                    catalysts
                        .into_iter()
                        .zip(#ident)
                        .map(|(c, s)| struct_patch::traits::Catalyst::bind(c, s))
                        .collect()
                },
            },
        }
    }

    /// The statement that splits a nested complex in `decouple`.
    /// `complex` is the expression that gives the nested complex.
    pub fn to_decouple_stream(&self, complex: TokenStream) -> Option<TokenStream> {
        let ident = &self.ident;
        let binding = self.catalyst_binding();
        match self.nested.as_ref()? {
            Nested { vec: false, .. } => Some(quote! {
                let (#binding, #ident) = struct_patch::traits::Complex::decouple(#complex);
            }),
            Nested { vec: true, .. } => Some(quote! {
                let (#binding, #ident) = #complex
                    .into_iter()
                    .map(struct_patch::traits::Complex::decouple)
                    .unzip();
            }),
        }
    }

    /// Generate the token stream for reading a field via ptr::read for struct construction
    #[cfg(feature = "unsafe")]
    pub fn to_ptr_read_stream(&self, source: &Ident) -> Result<TokenStream> {
        let ident = &self.ident;
        if self.nested.is_some() {
            // `decouple` already split the nested complex
            let binding = self.catalyst_binding();
            return Ok(quote! { #ident: #binding, });
        }
        Ok(quote! {
            #ident: core::ptr::read(&#source.#ident),
        })
    }

    /// Generate the token stream for reading a field via ptr::read as a function argument
    #[cfg(feature = "unsafe")]
    pub fn to_ptr_read_arg_stream(&self, source: &Ident) -> Result<TokenStream> {
        let ident = &self.ident;
        if self.nested.is_some() {
            // `decouple` already split the nested complex
            return Ok(quote! { #ident, });
        }
        Ok(quote! {
            core::ptr::read(&#source.#ident),
        })
    }

    /// A catalyst field as a field of the complex
    fn from_cat_ast_field(field: &Field) -> Field {
        Field {
            attrs: Vec::new(),
            attributes: field.attributes.clone(),
            ident: field.ident.clone(),
            ty: field.ty.clone(),
            nested: None,
        }
    }

    /// Parse the Catalyst struct field
    pub fn from_cat_ast(
        syn::Field {
            ident, ty, attrs, ..
        }: syn::Field,
    ) -> Result<Field> {
        let mut attributes = Vec::new();
        let mut nested = None;
        for attr in attrs.iter() {
            let attr_str = attr.path().to_string();
            if attr_str != COMPLEX {
                continue;
            }
            attr.parse_nested_meta(|meta| {
                let path = meta.path.to_string();
                match path.as_str() {
                    ATTRIBUTE => {
                        // #[complex(attribute(serde(default))]
                        let content;
                        parenthesized!(content in meta.input);
                        let attribute: TokenStream = content.parse()?;
                        attributes.push(attribute);
                    }
                    CONFORMATION => {
                        // #[complex(conformation = ComplexStruct)]
                        // #[complex(conformation = Vec<ComplexStruct>)]
                        let value = meta.value()?;
                        let ty = if value.peek(LitStr) {
                            value.parse::<LitStr>()?.parse()?
                        } else {
                            value.parse()?
                        };
                        nested = Some(Nested::from_type(ty));
                    }
                    NAME => {
                        return Err(
                            meta.error("`name` on a catalyst field was renamed to `conformation`")
                        );
                    }
                    _ => {}
                }
                Ok(())
            })?;
        }
        Ok(Field {
            ident,
            ty,
            attributes,
            attrs: Vec::new(),
            nested,
        })
    }
    pub fn from_ast(
        syn::Field {
            ident, ty, attrs, ..
        }: syn::Field,
    ) -> Field {
        Field {
            ident,
            ty,
            attrs,
            attributes: Vec::new(),
            nested: None,
        }
    }
}

trait ToStr {
    fn to_string(&self) -> String;
}

impl ToStr for syn::Path {
    fn to_string(&self) -> String {
        self.to_token_stream().to_string()
    }
}

/// The substrate named by `#[catalyst(bind = ...)]`, in either accepted form:
/// an ident path (`bind = Base`) or a string (`bind = "module:Base"`).
struct BindTarget {
    struct_name: String,
    /// Module path of the substrate, from the string form only; `None` for the
    /// ident form, which scans the whole crate.
    module: Option<String>,
    span: Span,
}

fn get_struct(meta: &ParseNestedMeta) -> syn::Result<Option<BindTarget>> {
    let expr: syn::Expr = meta.value()?.parse()?;
    let mut value = &expr;
    while let syn::Expr::Group(e) = value {
        value = &e.expr;
    }
    match value {
        // Ident form: `bind = Base`; a multi-segment path keeps its last segment.
        syn::Expr::Path(syn::ExprPath { path, .. }) => Ok(path.segments.last().map(|seg| BindTarget {
            struct_name: seg.ident.to_string(),
            module: None,
            span: seg.ident.span(),
        })),
        // String form: `bind = "module:Base"` or `bind = "Base"`; split at the
        // last `:` so `"foo::bar:Base"` names module `foo::bar`, struct `Base`.
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(lit),
            ..
        }) => {
            let string = lit.value();
            Ok(Some(match string.rsplit_once(':') {
                Some((module, struct_name)) => BindTarget {
                    struct_name: struct_name.to_owned(),
                    module: Some(module.to_owned()),
                    span: lit.span(),
                },
                None => BindTarget {
                    struct_name: string,
                    module: None,
                    span: lit.span(),
                },
            }))
        }
        _ => Ok(None),
    }
}
