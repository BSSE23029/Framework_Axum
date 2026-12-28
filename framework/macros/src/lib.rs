//! `api!` turns one declaration into a `fn() -> fw_core::Route`. By default it runs one checked query;
//! `transaction:` names a handler instead, for the APIs that need several.
use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{bracketed, punctuated::Punctuated, Expr, Ident, LitBool, LitFloat, LitInt, LitStr, Path, Token, Type};

#[derive(Default)]
struct Api {
    name: Option<Ident>,
    route: Option<(Ident, LitStr)>,
    public: bool,
    permissions: Vec<LitStr>,
    cross_tenant: bool,
    input: Option<Type>,
    output: Option<Type>,
    sql: Option<LitStr>,
    params: Option<Vec<Expr>>,
    fetch: Option<Ident>,
    transaction: Option<Path>,
    before: Option<Path>,
    after: Option<Path>,
    committed: Option<Path>,
    message: Option<LitStr>,
    audit: Option<LitStr>,
    otp: bool,
    files: bool,
    /// Calls on the finished route: platforms, version, step, encryption, body size.
    route_rules: Vec<Tokens>,
}

fn list<T: Parse>(s: ParseStream) -> syn::Result<Vec<T>> {
    let inner;
    bracketed!(inner in s);
    Ok(Punctuated::<T, Token![,]>::parse_terminated(&inner)?
        .into_iter()
        .collect())
}

impl Parse for Api {
    fn parse(s: ParseStream) -> syn::Result<Self> {
        let mut a = Api::default();
        while !s.is_empty() {
            let key: Ident = s.parse()?;
            s.parse::<Token![:]>()?;
            match key.to_string().as_str() {
                "name" => a.name = Some(s.parse()?),
                "route" => a.route = Some((s.parse()?, s.parse()?)),
                "auth" => {
                    let v: Ident = s.parse()?;
                    a.public = v == "public";
                    if !a.public && v != "session" {
                        return Err(syn::Error::new(v.span(), "auth is `public` or `session`"));
                    }
                }
                // One name, or a list that must all be held.
                "permission" if s.peek(syn::token::Bracket) => a.permissions = list(s)?,
                "permission" => a.permissions = vec![s.parse()?],
                "cross_tenant" => a.cross_tenant = s.parse::<LitBool>()?.value,
                "input" => a.input = Some(s.parse()?),
                "output" => a.output = Some(s.parse()?),
                "sql" => a.sql = Some(s.parse()?),
                "params" => a.params = Some(list(s)?),
                "fetch" => a.fetch = Some(s.parse()?),
                "transaction" => a.transaction = Some(s.parse()?),
                "before" => a.before = Some(s.parse()?),
                "after" => a.after = Some(s.parse()?),
                "committed" => a.committed = Some(s.parse()?),
                "audit" => a.audit = Some(s.parse()?),
                // The `messages` code answered on success, in the caller's language.
                "message" => a.message = Some(s.parse()?),
                "otp" => a.otp = s.parse::<LitBool>()?.value,
                // Takes multipart file parts in `ctx.files`. Browsers and curl send those unencrypted.
                "files" => {
                    a.files = s.parse::<LitBool>()?.value;
                    if a.files {
                        a.route_rules.push(quote!(.plain()));
                    }
                }
                "platforms" => {
                    let names: Vec<LitStr> = list(s)?;
                    a.route_rules.push(quote!(.only(&[#(#names),*])));
                }
                "version" => {
                    let v: LitFloat = s.parse()?;
                    a.route_rules.push(quote!(.version(#v)));
                }
                "step" => {
                    let v: LitInt = s.parse()?;
                    a.route_rules.push(quote!(.step(#v)));
                }
                "encryption" => {
                    if !s.parse::<LitBool>()?.value {
                        a.route_rules.push(quote!(.plain()));
                    }
                }
                "max_body" => {
                    let v: Expr = s.parse()?;
                    a.route_rules.push(quote!(.max_body(#v)));
                }
                other => return Err(syn::Error::new(key.span(), format!("unknown key `{other}`"))),
            }
            if !s.is_empty() {
                s.parse::<Token![,]>()?;
            }
        }
        Ok(a)
    }
}

#[proc_macro]
pub fn api(tokens: TokenStream) -> TokenStream {
    let a = syn::parse_macro_input!(tokens as Api);
    expand(a).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// The one query with the type it yields.
fn single_query(a: &Api, name: &Ident, output: &Type) -> syn::Result<(Tokens, Tokens)> {
    let missing = |k: &str| syn::Error::new(Span::call_site(), format!("api! needs `{k}`"));
    let sql = a.sql.as_ref().ok_or_else(|| missing("sql` or `transaction"))?;
    let fetch = a.fetch.as_ref().ok_or_else(|| missing("fetch"))?;
    let params = a.params.as_deref().unwrap_or_default();
    let tenant_bound = params
        .iter()
        .any(|p| quote!(#p).to_string().replace(' ', "").contains("ctx.tenant_id"));
    if !a.public && !a.cross_tenant && !tenant_bound {
        return Err(syn::Error::new(
            name.span(),
            "bind ctx.tenant_id, or declare cross_tenant: true",
        ));
    }
    let query = quote!(sqlx::query_file_as!(#output, #sql #(, #params)*));
    Ok(match fetch.to_string().as_str() {
        "one" => (quote!(#output), quote!(#query.fetch_one(&mut *tx).await?)),
        "optional" => (
            quote!(#output),
            quote!(#query.fetch_optional(&mut *tx).await?.ok_or(fw_core::Error::NotFound)?),
        ),
        "all" => (quote!(Vec<#output>), quote!(#query.fetch_all(&mut *tx).await?)),
        _ => return Err(syn::Error::new(fetch.span(), "fetch is one, optional or all")),
    })
}

fn expand(a: Api) -> syn::Result<Tokens> {
    let missing = |k: &str| syn::Error::new(Span::call_site(), format!("api! needs `{k}`"));
    let name = a.name.clone().ok_or_else(|| missing("name"))?;
    let (method, path) = a.route.clone().ok_or_else(|| missing("route"))?;
    let input = a.input.clone().ok_or_else(|| missing("input"))?;
    let output = a.output.clone().ok_or_else(|| missing("output"))?;
    let err = |message: &str| Err(syn::Error::new(name.span(), message));

    if a.public && (!a.permissions.is_empty() || a.otp || a.audit.is_some()) {
        return err("a public API has no user for `permission`, `otp` or `audit`");
    }
    if a.cross_tenant && a.permissions.is_empty() {
        return err("cross_tenant needs a permission");
    }
    let permissions = &a.permissions;
    let access = if a.public {
        quote!(fw_core::Access::Public)
    } else if permissions.len() > 1 {
        quote!(fw_core::Access::All(&[#(#permissions),*]))
    } else if let Some(p) = permissions.first() {
        quote!(fw_core::Access::Permission(#p))
    } else {
        quote!(fw_core::Access::Session)
    };
    let (result, call) = match &a.transaction {
        Some(handler) => {
            if a.sql.is_some() || a.params.is_some() || a.fetch.is_some() {
                return err("`transaction` replaces `sql`, `params` and `fetch`");
            }
            (quote!(#output), quote!(#handler(&app, &ctx, &mut tx, input).await?))
        }
        None => single_query(&a, &name, &output)?,
    };
    let otp = a
        .otp
        .then(|| quote!(fw_core::access::require_trusted_device(&app, &ctx).await?;));
    let no_files = (!a.files).then(|| {
        quote!(if !ctx.files.is_empty() {
            return Err(fw_core::Error::BadRequest("this API takes no files".into()));
        })
    });
    let before = a.before.map(|f| quote!(#f(&app, &ctx, &mut tx, &mut input).await?;));
    let after = a.after.map(|f| quote!(#f(&app, &ctx, &mut tx, &mut out).await?;));
    let message = a.message.map(|code| quote!(reply = reply.message(#code);));
    let audit = a
        .audit
        .map(|action| quote!(fw_core::audit::record(&mut tx, &ctx, #action, &req.path).await?;));
    let committed = a
        .committed
        .map(|f| quote!(if let Err(e) = #f(&app, &ctx, &out).await { reply = reply.follow_up_failed(e); }));
    let rules = &a.route_rules;

    Ok(quote! {
        pub fn #name() -> fw_core::Route {
            #[allow(unused_mut, unused_variables)]
            async fn handler(
                fw_core::axum::extract::State(app): fw_core::axum::extract::State<fw_core::App>,
                req: fw_core::Incoming,
            ) -> fw_core::Result<fw_core::Reply> {
                let ctx = fw_core::authorise(&app, &req, #access).await?;
                #no_files
                #otp
                let mut input: #input = req.input()?;
                let mut tx = app.db(&ctx).await?.begin().await?;
                #before
                let mut out: #result = #call;
                #after
                #audit
                tx.commit().await?;
                let mut reply = fw_core::Reply::ok(&out)?.renewed(&ctx);
                #message
                #committed
                Ok(reply)
            }
            fw_core::Route::new(stringify!(#method), #path, handler).access(#access) #(#rules)*
        }
    })
}
