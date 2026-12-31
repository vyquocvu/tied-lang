use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct ObjectFieldType {
    pub name: String,
    pub ty: Type,
    pub readonly: bool,
    pub optional: bool,
}

#[derive(Clone, Debug)]
pub enum Type {
    Number,
    String,
    Boolean,
    Void,
    Never,
    Error,
    TypeParam { id: usize, name: String },
    Array(Box<Type>),
    Promise(Box<Type>),
    Function {
        params: Vec<Type>,
        ret: Box<Type>,
    },
    Object {
        name: Option<String>,
        type_args: Vec<Type>,
        fields: Vec<ObjectFieldType>,
    },
    Enum {
        name: String,
        type_args: Vec<Type>,
    },
}

pub fn number_type() -> Type {
    Type::Number
}

pub fn string_type() -> Type {
    Type::String
}

pub fn boolean_type() -> Type {
    Type::Boolean
}

pub fn void_type() -> Type {
    Type::Void
}

pub fn never_type() -> Type {
    Type::Never
}

pub fn error_type() -> Type {
    Type::Error
}

pub fn type_param_type(id: usize, name: impl Into<String>) -> Type {
    Type::TypeParam {
        id,
        name: name.into(),
    }
}

pub fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

pub fn promise_of(inner: Type) -> Type {
    Type::Promise(Box::new(inner))
}

pub fn object_type(name: Option<String>, fields: Vec<ObjectFieldType>, type_args: Vec<Type>) -> Type {
    Type::Object {
        name,
        type_args,
        fields,
    }
}

pub fn enum_type(name: impl Into<String>, type_args: Vec<Type>) -> Type {
    Type::Enum {
        name: name.into(),
        type_args,
    }
}

pub fn substitute_type(ty: &Type, mapping: &HashMap<usize, Type>) -> Type {
    match ty {
        Type::TypeParam { id, .. } => mapping.get(id).cloned().unwrap_or_else(|| ty.clone()),
        Type::Array(element) => array_of(substitute_type(element, mapping)),
        Type::Promise(inner) => promise_of(substitute_type(inner, mapping)),
        Type::Function { params, ret } => Type::Function {
            params: params.iter().map(|p| substitute_type(p, mapping)).collect(),
            ret: Box::new(substitute_type(ret, mapping)),
        },
        Type::Object {
            name,
            fields,
            type_args,
        } => object_type(
            name.clone(),
            fields
                .iter()
                .map(|field| ObjectFieldType {
                    name: field.name.clone(),
                    ty: substitute_type(&field.ty, mapping),
                    readonly: field.readonly,
                    optional: field.optional,
                })
                .collect(),
            type_args.iter().map(|arg| substitute_type(arg, mapping)).collect(),
        ),
        Type::Enum { name, type_args } => enum_type(
            name.clone(),
            type_args.iter().map(|arg| substitute_type(arg, mapping)).collect(),
        ),
        _ => ty.clone(),
    }
}

pub fn is_primitive_type(ty: &Type) -> bool {
    matches!(ty, Type::Number | Type::String | Type::Boolean)
}

pub fn same_type(left: &Type, right: &Type) -> bool {
    match (left, right) {
        (Type::TypeParam { id: lid, .. }, Type::TypeParam { id: rid, .. }) => lid == rid,
        (Type::Array(le), Type::Array(re)) => same_type(le, re),
        (Type::Promise(li), Type::Promise(ri)) => same_type(li, ri),
        (
            Type::Function { params: lp, ret: lr },
            Type::Function { params: rp, ret: rr },
        ) => {
            lp.len() == rp.len()
                && lp.iter().zip(rp.iter()).all(|(a, b)| same_type(a, b))
                && same_type(lr, rr)
        }
        (
            Type::Object {
                fields: lf,
                ..
            },
            Type::Object {
                fields: rf,
                ..
            },
        ) => {
            if lf.len() != rf.len() {
                return false;
            }
            lf.iter().all(|field| {
                rf.iter()
                    .find(|candidate| candidate.name == field.name)
                    .is_some_and(|other| {
                        field.optional == other.optional && same_type(&field.ty, &other.ty)
                    })
            })
        }
        (
            Type::Enum {
                name: lname,
                type_args: largs,
            },
            Type::Enum {
                name: rname,
                type_args: rargs,
            },
        ) => {
            lname == rname
                && largs.len() == rargs.len()
                && largs.iter().zip(rargs.iter()).all(|(a, b)| same_type(a, b))
        }
        (Type::Number, Type::Number)
        | (Type::String, Type::String)
        | (Type::Boolean, Type::Boolean)
        | (Type::Void, Type::Void)
        | (Type::Never, Type::Never)
        | (Type::Error, Type::Error) => true,
        _ => false,
    }
}

pub fn is_assignable(from: &Type, to: &Type) -> bool {
    if matches!(from, Type::Error) || matches!(to, Type::Error) {
        return true;
    }
    if matches!(from, Type::Never) {
        return true;
    }
    if matches!(to, Type::Never) {
        return false;
    }
    if matches!(from, Type::TypeParam { .. }) || matches!(to, Type::TypeParam { .. }) {
        return same_type(from, to);
    }
    if let (Type::Array(fe), Type::Array(te)) = (from, to) {
        return is_assignable(fe, te);
    }
    if let (Type::Promise(fi), Type::Promise(ti)) = (from, to) {
        return is_assignable(fi, ti);
    }
    if let (
        Type::Function { params: fp, ret: fr },
        Type::Function { params: tp, ret: tr },
    ) = (from, to)
    {
        // Parameters are contravariant, the return type is covariant.
        return fp.len() == tp.len()
            && fp.iter().zip(tp.iter()).all(|(f, t)| is_assignable(t, f))
            && is_assignable(fr, tr);
    }
    if let (
        Type::Object {
            fields: ff, ..
        },
        Type::Object {
            fields: tf, ..
        },
    ) = (from, to)
    {
        let no_extra = ff
            .iter()
            .all(|source_field| tf.iter().any(|target_field| target_field.name == source_field.name));
        if !no_extra {
            return false;
        }
        return tf.iter().all(|target_field| {
            match ff.iter().find(|candidate| candidate.name == target_field.name) {
                Some(source_field) => {
                    (!source_field.optional || target_field.optional)
                        && is_assignable(&source_field.ty, &target_field.ty)
                }
                None => target_field.optional,
            }
        });
    }
    if let (
        Type::Enum {
            name: fname,
            type_args: fargs,
        },
        Type::Enum {
            name: tname,
            type_args: targs,
        },
    ) = (from, to)
    {
        return fname == tname
            && fargs.len() == targs.len()
            && fargs.iter().zip(targs.iter()).all(|(a, b)| is_assignable(a, b));
    }
    matches!(
        (from, to),
        (Type::Number, Type::Number)
            | (Type::String, Type::String)
            | (Type::Boolean, Type::Boolean)
            | (Type::Void, Type::Void)
    )
}

pub fn type_to_string(ty: &Type) -> String {
    match ty {
        Type::Number => "number".to_string(),
        Type::String => "string".to_string(),
        Type::Boolean => "boolean".to_string(),
        Type::Void => "void".to_string(),
        Type::Never => "never".to_string(),
        Type::Error => "<error>".to_string(),
        Type::TypeParam { name, .. } => name.clone(),
        Type::Array(element) => match element.as_ref() {
            Type::Function { .. } => format!("({})[]", type_to_string(element)),
            _ => format!("{}[]", type_to_string(element)),
        },
        Type::Promise(inner) => format!("Promise<{}>", type_to_string(inner)),
        Type::Function { params, ret } => format!(
            "({}) => {}",
            params.iter().map(type_to_string).collect::<Vec<_>>().join(", "),
            type_to_string(ret)
        ),
        Type::Object {
            name, fields, type_args,
        } => {
            if let Some(name) = name {
                if type_args.is_empty() {
                    name.clone()
                } else {
                    format!(
                        "{}<{}>",
                        name,
                        type_args
                            .iter()
                            .map(type_to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            } else {
                format!(
                    "{{ {} }}",
                    fields
                        .iter()
                        .map(|field| {
                            let opt = if field.optional { "?" } else { "" };
                            format!("{}{}: {}", field.name, opt, type_to_string(&field.ty))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        }
        Type::Enum { name, type_args } => {
            if type_args.is_empty() {
                name.clone()
            } else {
                format!(
                    "{}<{}>",
                    name,
                    type_args
                        .iter()
                        .map(type_to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        }
    }
}
