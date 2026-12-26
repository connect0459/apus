use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::BinOp;
use crate::ast::composition_members;
use crate::check::{
    EntryOp, HofOp, Listing, SetOp, array_text_function, boxed_requirement, characters_function,
    combine_function, contains_function, entry_function, env_drop_function, equality_function,
    generic_text_function, hash_function, higher_order_function, joined_function, pairs_function,
    property_function, range_function, repeating_function, set_from_array_function, set_function,
    show_function, split_function, table_listing_function, table_text_function,
};
use crate::sigs::{
    ARRAY_TEXT, CHARACTERS, COMBINE, COMPARABLE, CONTAINS, Conformer, EQUAL, EQUATABLE,
    GENERIC_ELEMENT_TEXT, GENERIC_TEXT, HASH, JOINED, NONE_CASE, NUMERIC, RANGE, REPEATING, SHOW,
    SHOW_ELEMENT, SOME_CASE, SPLIT, Signatures, TABLE_TEXT, TO_SET,
};
use crate::tir::{
    CONFORMS_METHOD, CONFORMS_NONCLASS, Conversion, Descriptor, Dispatched, TExpr, TFunc, TStmt,
    Witnessed,
};
use crate::types::Ty;

const INSTANCE_LIMIT: usize = 2000;

fn note_dependency(direct: &RefCell<Vec<usize>>, id: usize) {
    let mut direct = direct.borrow_mut();
    if !direct.contains(&id) {
        direct.push(id);
    }
}

fn convert_value(sigs: &Signatures, value: TExpr, conversion: Conversion) -> Result<TExpr, String> {
    let held = value.ty();
    let fail = |e: crate::check::CheckError| e.message().to_string();
    let to_target = |value: TExpr, target: Ty| -> Result<TExpr, String> {
        if held.is_class() {
            return Ok(TExpr::Retag(Box::new(value), target));
        }
        let boxed = sigs.box_of(held, 0).map_err(fail)?;
        Ok(TExpr::Retag(
            Box::new(sigs.construct(boxed, vec![value])),
            target,
        ))
    };
    match conversion {
        Conversion::ToExistential { target } => to_target(value, target),
        Conversion::Cast {
            protocol,
            target,
            optional,
            forced,
            checked,
        } => {
            let evaluated = |result: TExpr, value: TExpr| TExpr::Then {
                value: Box::new(result),
                after: vec![TStmt::Eval(value)],
            };
            let none = || {
                let inner = sigs.unwrapped(optional).unwrap_or(Ty::Int);
                TExpr::StructInit {
                    ty: optional,
                    args: vec![TExpr::Int(NONE_CASE as i64), TExpr::Zero(inner)],
                }
            };
            if sigs.conforms(held, &protocol) {
                if !checked {
                    return Ok(evaluated(TExpr::Bool(true), value));
                }
                let converted = to_target(value, target)?;
                if forced {
                    return Ok(converted);
                }
                return Ok(TExpr::StructInit {
                    ty: optional,
                    args: vec![TExpr::Int(SOME_CASE as i64), converted],
                });
            }
            if !checked {
                return Ok(evaluated(TExpr::Bool(false), value));
            }
            let absent = evaluated(none(), value);
            Ok(if forced {
                TExpr::Unwrap {
                    base: Box::new(absent),
                    ty: target,
                }
            } else {
                absent
            })
        }
    }
}

fn resolve_witness(
    sigs: &Signatures,
    protocol: &str,
    method: &str,
    self_ty: Ty,
    method_args: &[Ty],
) -> Result<Witnessed, String> {
    match resolve_witness_of(sigs, protocol, method, self_ty)? {
        Witnessed::Call {
            callee,
            mut type_args,
        } => {
            type_args.extend_from_slice(method_args);
            Ok(Witnessed::Call { callee, type_args })
        }
        other => Ok(other),
    }
}

fn resolve_witness_of(
    sigs: &Signatures,
    protocol: &str,
    method: &str,
    self_ty: Ty,
) -> Result<Witnessed, String> {
    let name = sigs.type_name(self_ty);
    let missing = || format!("type '{name}' does not conform to the protocol '{protocol}'");
    if !sigs.conforms(self_ty, protocol) {
        return Err(missing());
    }
    match (protocol, method) {
        (EQUATABLE, "==")
            if matches!(
                self_ty,
                Ty::Int | Ty::Double | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_)
            ) =>
        {
            Ok(Witnessed::Operator(BinOp::Eq))
        }
        (EQUATABLE, "==") => Ok(Witnessed::Call {
            callee: EQUAL.to_string(),
            type_args: vec![self_ty],
        }),
        (NUMERIC, op) => Ok(Witnessed::Operator(match op {
            "+" => BinOp::Add,
            "-" => BinOp::Sub,
            _ => BinOp::Mul,
        })),
        (COMPARABLE, op) => {
            let op = match op {
                "<" => BinOp::Lt,
                ">" => BinOp::Gt,
                "<=" => BinOp::Le,
                _ => BinOp::Ge,
            };
            Ok(Witnessed::Operator(op))
        }
        _ if method.starts_with("$sfn_")
            || method.starts_with("$sget_")
            || method.starts_with("$sset_") =>
        {
            let owner = sigs
                .owner_name(self_ty)
                .ok_or_else(|| format!("type '{name}' has no static method '{method}'"))?;
            let callee = format!("{owner}.{method}");
            if sigs.func(&callee).is_none() {
                return Err(format!("type '{name}' has no static method '{method}'"));
            }
            Ok(Witnessed::Call {
                callee,
                type_args: sigs.type_arguments(self_ty),
            })
        }
        _ if method.starts_with("init(") => {
            let initializer = sigs
                .protocol_requirement(protocol, method)
                .and_then(|requirement| sigs.matching_initializer(self_ty, requirement))
                .or_else(|| {
                    let owner = sigs.owner_name(self_ty)?;
                    let own = format!("{owner}.{method}");
                    sigs.func(&own).map(|_| own)
                })
                .ok_or_else(|| format!("type '{name}' has no initializer '{method}'"))?;
            Ok(Witnessed::Call {
                callee: initializer,
                type_args: sigs.type_arguments(self_ty),
            })
        }
        _ => {
            let Some(qualified) = sigs.resolve_method(self_ty, method) else {
                if sigs.stored_property(self_ty, method).is_some() {
                    return Ok(Witnessed::Call {
                        callee: method.to_string(),
                        type_args: vec![self_ty],
                    });
                }
                let default = sigs
                    .extension_method(self_ty, method, &[])
                    .ok_or_else(|| format!("type '{name}' has no method '{method}'"))?;
                return Ok(Witnessed::Call {
                    callee: default,
                    type_args: vec![self_ty],
                });
            };
            let slot = if self_ty.is_class() && sigs.is_overridden_below(self_ty, method) {
                sigs.vtable_slot(self_ty, method)
            } else {
                None
            };
            Ok(match slot {
                Some(slot) => Witnessed::Slot(slot),
                None => Witnessed::Call {
                    callee: qualified,
                    type_args: sigs.type_arguments(self_ty),
                },
            })
        }
    }
}

pub type GenericProvider<'a> = &'a mut dyn FnMut(&str) -> Result<Rc<TFunc>, String>;

pub struct Instantiator<'a> {
    sigs: &'a Signatures,
    provider: GenericProvider<'a>,
    ids: HashMap<String, usize>,
    funcs: Vec<TFunc>,
    deps: Vec<Vec<usize>>,
    layout: Vec<(String, Vec<String>)>,
}

impl<'a> Instantiator<'a> {
    pub fn new(sigs: &'a Signatures, provider: GenericProvider<'a>) -> Self {
        Self {
            sigs,
            provider,
            ids: HashMap::new(),
            funcs: Vec::new(),
            deps: Vec::new(),
            layout: sigs.witness_layout(),
        }
    }

    pub fn instances(&self) -> &[TFunc] {
        &self.funcs
    }

    pub fn closure(&self, direct: &[usize]) -> Vec<usize> {
        let mut seen = vec![false; self.funcs.len()];
        let mut order = Vec::new();
        let mut stack: Vec<usize> = direct.to_vec();
        while let Some(id) = stack.pop() {
            if std::mem::replace(&mut seen[id], true) {
                continue;
            }
            order.push(id);
            stack.extend(self.deps[id].iter().copied());
        }
        order.sort_unstable();
        order
    }

    pub fn resolve(&mut self, func: &TFunc) -> Result<(TFunc, Vec<usize>), String> {
        let direct: RefCell<Vec<usize>> = RefCell::new(Vec::new());
        let sigs = self.sigs;
        let me = RefCell::new(&mut *self);
        let rewritten = {
            let mut ty = |t: Ty| Ok::<Ty, String>(t);
            let mut call = |callee: String, type_args: Vec<Ty>| {
                if type_args.is_empty() {
                    return Ok((callee, type_args));
                }
                let mut me = me.borrow_mut();
                let id = me.instance_for(&callee, &type_args)?;
                note_dependency(&direct, id);
                Ok((me.funcs[id].name().to_string(), Vec::new()))
            };
            let mut witness = |protocol: &str, method: &str, self_ty: Ty, method_args: &[Ty]| {
                resolve_witness(sigs, protocol, method, self_ty, method_args)
            };
            let mut dispatch = |protocol: &str, method: &str| {
                me.borrow_mut()
                    .dispatch_cases(protocol, method, &direct)
                    .map(Some)
            };
            let mut describe = |class: Ty| me.borrow_mut().describe(class, &direct);
            let mut convert = |_: TExpr, _: Conversion| {
                Err::<Option<TExpr>, String>("internal error: an unresolved conversion".to_string())
            };
            func.rewrite(
                func.name().to_string(),
                &mut ty,
                &mut call,
                &mut witness,
                &mut dispatch,
                &mut describe,
                &mut convert,
            )?
        };
        Ok((rewritten, direct.into_inner()))
    }

    fn describe(
        &mut self,
        class: Ty,
        direct: &RefCell<Vec<usize>>,
    ) -> Result<Option<Box<Descriptor>>, String> {
        let sigs = self.sigs;
        let class = if matches!(
            class,
            Ty::Int
                | Ty::Double
                | Ty::Bool
                | Ty::Str
                | Ty::Char
                | Ty::Void
                | Ty::Struct(_)
                | Ty::Enum(_)
        ) && !sigs.has_param(class)
        {
            sigs.box_of(class, 0).map_err(|e| e.message().to_string())?
        } else {
            class
        };
        let Ty::Class(id) = class else {
            return Ok(None);
        };
        if sigs.has_param(class) || sigs.existential_protocol(class).is_some() {
            return Ok(None);
        }
        let shown = sigs.box_target(class).unwrap_or(class);
        let parent = match sigs.superclass(class) {
            Some(parent) => self.describe(parent, direct)?,
            None => None,
        };
        if let Some((qualified, arguments)) = sigs.deinit_of(class)
            && !arguments.is_empty()
        {
            let instance = self.instance_for(&qualified, &arguments)?;
            note_dependency(direct, instance);
        }
        let mut methods = Vec::new();
        for name in sigs.vtable_methods(class) {
            let (qualified, owner) = sigs
                .resolve_method_owner(class, &name)
                .ok_or_else(|| format!("'{}' has no method '{name}'", sigs.type_name(class)))?;
            let arguments = sigs.type_arguments(owner);
            if arguments.is_empty() {
                methods.push(qualified);
            } else {
                let instance = self.instance_for(&qualified, &arguments)?;
                note_dependency(direct, instance);
                methods.push(self.funcs[instance].name().to_string());
            }
        }
        let shows = self.shows(class, direct)?;
        let drop = sigs.drop_name(id);
        let witnesses = self.witness_table(class, &drop, direct)?;
        Ok(Some(Box::new(
            Descriptor::new(sigs.descriptor_name(class), id, drop, parent, methods)
                .with_type_name(sigs.runtime_name(shown))
                .with_shows(shows)
                .with_witnesses(witnesses),
        )))
    }

    /// The text functions of a class whose instances can be held by a protocol
    /// value; the compiler's own classes cannot.
    fn shows(&mut self, class: Ty, direct: &RefCell<Vec<usize>>) -> Result<Vec<String>, String> {
        let sigs = self.sigs;
        let boxed = sigs.box_target(class);
        let printable = boxed.is_some()
            || sigs.is_declared_struct(class)
            || sigs.array_element(class).is_some()
            || sigs.table_parts(class).is_some();
        if !printable {
            return Ok(Vec::new());
        }
        let text = self.show_instance(boxed, class, SHOW, direct)?;
        let quoted = matches!(boxed, Some(Ty::Str | Ty::Char));
        let element = if quoted {
            self.show_instance(boxed, class, SHOW_ELEMENT, direct)?
        } else {
            text.clone()
        };
        Ok(vec![text, element])
    }

    fn show_instance(
        &mut self,
        boxed: Option<Ty>,
        class: Ty,
        method: &str,
        direct: &RefCell<Vec<usize>>,
    ) -> Result<String, String> {
        let id = match boxed {
            Some(value) => self.boxed_instance(value, class, method)?,
            None => self.instance_for(method, &[class])?,
        };
        note_dependency(direct, id);
        Ok(self.funcs[id].name().to_string())
    }

    fn conformance(&mut self, protocol: &str) -> Result<Dispatched, String> {
        let sigs = self.sigs;
        if let Some(slot) = sigs.witness_slot(protocol, None) {
            return Ok(Dispatched::Witness(slot));
        }
        let tags = sigs
            .existential_conformers(protocol)
            .map_err(|e| e.message().to_string())?
            .into_iter()
            .map(|conformer| match conformer {
                Conformer::Class(Ty::Class(id))
                | Conformer::Boxed {
                    boxed: Ty::Class(id),
                    ..
                } => (i64::try_from(id.index()).unwrap_or(i64::MAX), String::new()),
                _ => (-1, String::new()),
            })
            .collect();
        Ok(Dispatched::Chain(tags))
    }

    fn dispatch_cases(
        &mut self,
        protocol: &str,
        method: &str,
        direct: &RefCell<Vec<usize>>,
    ) -> Result<Dispatched, String> {
        let sigs = self.sigs;
        if method == CONFORMS_NONCLASS {
            return Err(format!(
                "a value that is not a class reference cannot be cast to the protocol '{protocol}'; store it in a protocol value first"
            ));
        }
        if method == CONFORMS_METHOD {
            let Some(members) = composition_members(protocol) else {
                return self.conformance(protocol);
            };
            let tests = members
                .into_iter()
                .map(|member| match sigs.class_named(member) {
                    Some(class) => self
                        .describe(class, direct)?
                        .map(Dispatched::Instance)
                        .ok_or_else(|| format!("cannot cast to '{member}'")),
                    None => self.conformance(member),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Dispatched::All(tests));
        }
        if method == SHOW || method == SHOW_ELEMENT {
            let element = usize::from(method == SHOW_ELEMENT);
            return Ok(Dispatched::Show(element));
        }
        if let Some(slot) = sigs.witness_slot(protocol, Some(method)) {
            return Ok(Dispatched::Witness(slot));
        }
        let conformers = sigs
            .existential_conformers(protocol)
            .map_err(|e| e.message().to_string())?;
        if conformers.is_empty() {
            return Ok(Dispatched::Chain(Vec::new()));
        }
        let tag = |ty: Ty| match ty {
            Ty::Class(id) => i64::try_from(id.index()).unwrap_or(i64::MAX),
            _ => -1,
        };
        let mut cases = Vec::with_capacity(conformers.len());
        for conformer in conformers {
            let ty = match conformer {
                Conformer::Class(ty) => ty,
                Conformer::Boxed { boxed, .. } => boxed,
            };
            let callee = self.conformer_callee(conformer, method, direct)?;
            cases.push((tag(ty), callee));
        }
        Ok(Dispatched::Chain(cases))
    }

    fn conformer_callee(
        &mut self,
        conformer: Conformer,
        method: &str,
        direct: &RefCell<Vec<usize>>,
    ) -> Result<String, String> {
        let sigs = self.sigs;
        match conformer {
            Conformer::Class(ty) => {
                let arguments = sigs.type_arguments(ty);
                match sigs.resolve_method(ty, method) {
                    Some(callee) if arguments.is_empty() => Ok(callee),
                    Some(callee) => {
                        let id = self.instance_for(&callee, &arguments)?;
                        note_dependency(direct, id);
                        Ok(self.funcs[id].name().to_string())
                    }
                    None => {
                        let default = if sigs.stored_property(ty, method).is_some() {
                            method.to_string()
                        } else {
                            sigs.extension_method(ty, method, &[]).ok_or_else(|| {
                                format!("'{}' has no method '{method}'", sigs.type_name(ty))
                            })?
                        };
                        let id = self.instance_for(&default, &[ty])?;
                        note_dependency(direct, id);
                        Ok(self.funcs[id].name().to_string())
                    }
                }
            }
            Conformer::Boxed { value, boxed } => {
                let id = self.boxed_instance(value, boxed, method)?;
                note_dependency(direct, id);
                Ok(self.funcs[id].name().to_string())
            }
        }
    }

    fn witness_table(
        &mut self,
        class: Ty,
        drop: &str,
        direct: &RefCell<Vec<usize>>,
    ) -> Result<Vec<String>, String> {
        let sigs = self.sigs;
        if self.layout.is_empty() {
            return Ok(Vec::new());
        }
        let (subject, conformer) = match sigs.box_target(class) {
            Some(value) => (
                value,
                Conformer::Boxed {
                    value,
                    boxed: class,
                },
            ),
            None => (class, Conformer::Class(class)),
        };
        let mut table = vec![String::new(); sigs.witness_size()];
        let mut base = 0;
        for (protocol, methods) in self.layout.clone() {
            if sigs.conforms(subject, &protocol) {
                table[base] = drop.to_string();
                for (index, method) in methods.iter().enumerate() {
                    if let Ok(callee) = self.conformer_callee(conformer.clone(), method, direct) {
                        table[base + 1 + index] = callee;
                    }
                }
            }
            base += 1 + methods.len();
        }
        Ok(table)
    }

    fn boxed_instance(&mut self, value: Ty, boxed: Ty, method: &str) -> Result<usize, String> {
        let sigs = self.sigs;
        let name = format!("$box<{}>.{method}", sigs.type_name(value));
        if let Some(id) = self.ids.get(&name) {
            return Ok(*id);
        }
        if self.funcs.len() >= INSTANCE_LIMIT {
            return Err(format!(
                "too many generic instances while creating '{name}'"
            ));
        }
        let (qualified, type_args) = match sigs.resolve_method(value, method) {
            _ if method == SHOW || method == SHOW_ELEMENT => (method.to_string(), vec![value]),
            Some(own) => (own, sigs.type_arguments(value)),
            None if sigs.stored_property(value, method).is_some() => {
                (method.to_string(), vec![value])
            }
            None => (
                sigs.extension_method(value, method, &[]).ok_or_else(|| {
                    format!("'{}' has no method '{method}'", sigs.type_name(value))
                })?,
                vec![value],
            ),
        };
        let func = boxed_requirement(sigs, name.clone(), boxed, value, &qualified, type_args)
            .map_err(|e| e.message().to_string())?;
        let id = self.funcs.len();
        self.ids.insert(name, id);
        self.funcs.push(func.clone());
        self.deps.push(Vec::new());
        let (rewritten, direct) = self.resolve(&func)?;
        self.funcs[id] = rewritten;
        self.deps[id] = direct;
        Ok(id)
    }

    fn instance_for(&mut self, callee: &str, args: &[Ty]) -> Result<usize, String> {
        let mangled = self.sigs.mangled_call(callee, args);
        if let Some(id) = self.ids.get(&mangled) {
            return Ok(*id);
        }
        if self.funcs.len() >= INSTANCE_LIMIT {
            return Err(format!(
                "too many generic instances while instantiating '{mangled}'"
            ));
        }
        let sigs = self.sigs;
        let generic = if callee == "$zip" || callee == "$enumerated" || callee == "$fromPairs" {
            Rc::new(
                pairs_function(sigs, callee, args, mangled.clone())
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == "$envdrop" {
            Rc::new(
                env_drop_function(sigs, args.len().saturating_sub(1), mangled.clone())
                    .map_err(|e| e.message().to_string())?,
            )
        } else if let Some(op) = EntryOp::from_callee(callee) {
            Rc::new(
                entry_function(sigs, op, args, mangled.clone())
                    .map_err(|e| e.message().to_string())?,
            )
        } else if let Some(op) = HofOp::from_callee(callee) {
            Rc::new(
                higher_order_function(sigs, op, args, mangled.clone())
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == TO_SET {
            Rc::new(
                args.first()
                    .map(|ty| set_from_array_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for a set".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == REPEATING {
            Rc::new(
                args.first()
                    .map(|ty| repeating_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for repeating".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if let Some(op) = SetOp::from_callee(callee) {
            Rc::new(
                args.first()
                    .map(|ty| set_function(sigs, *ty, mangled.clone(), op))
                    .ok_or_else(|| "internal error: no type for a set operation".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == COMBINE {
            Rc::new(
                args.first()
                    .map(|ty| combine_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type to combine".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == HASH {
            Rc::new(
                args.first()
                    .map(|ty| hash_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for hash".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if let Some(kind) = Listing::from_callee(callee) {
            Rc::new(
                args.first()
                    .map(|ty| table_listing_function(sigs, *ty, mangled.clone(), kind))
                    .ok_or_else(|| "internal error: no type for a listing".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == RANGE {
            Rc::new(range_function(sigs, mangled.clone()).map_err(|e| e.message().to_string())?)
        } else if callee == CHARACTERS {
            Rc::new(
                characters_function(sigs, mangled.clone()).map_err(|e| e.message().to_string())?,
            )
        } else if callee == SPLIT {
            Rc::new(split_function(sigs, mangled.clone()).map_err(|e| e.message().to_string())?)
        } else if callee == JOINED {
            Rc::new(joined_function(sigs, mangled.clone()).map_err(|e| e.message().to_string())?)
        } else if callee == ARRAY_TEXT {
            Rc::new(
                args.first()
                    .map(|ty| array_text_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for array text".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == SHOW || callee == SHOW_ELEMENT {
            Rc::new(
                args.first()
                    .map(|ty| show_function(sigs, *ty, mangled.clone(), callee == SHOW_ELEMENT))
                    .ok_or_else(|| "internal error: no type for show".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == GENERIC_TEXT || callee == GENERIC_ELEMENT_TEXT {
            let quoted = callee == GENERIC_ELEMENT_TEXT;
            Rc::new(
                args.first()
                    .map(|ty| generic_text_function(sigs, *ty, mangled.clone(), quoted))
                    .ok_or_else(|| "internal error: no type for text".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == TABLE_TEXT {
            Rc::new(
                args.first()
                    .map(|ty| table_text_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for table text".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == CONTAINS {
            Rc::new(
                args.first()
                    .map(|ty| contains_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for contains".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee == EQUAL {
            Rc::new(
                args.first()
                    .map(|ty| equality_function(sigs, *ty, mangled.clone()))
                    .ok_or_else(|| "internal error: no type for equality".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else if callee.starts_with("$get_") || callee.starts_with("$set_") {
            Rc::new(
                args.first()
                    .map(|ty| property_function(sigs, mangled.clone(), callee, *ty))
                    .ok_or_else(|| "internal error: no type for a property".to_string())?
                    .map_err(|e| e.message().to_string())?,
            )
        } else {
            (self.provider)(callee)?
        };
        let generic = match sigs.func(callee).filter(|sig| !sig.packs().is_empty()) {
            Some(sig) => Rc::new(expand_packs(sigs, sig.packs(), args, &generic)?),
            None => generic,
        };
        let mut ty = |t: Ty| {
            sigs.subst(t, args, &[], 0)
                .map_err(|e| e.message().to_string())
        };
        let mut keep = |c: String, a: Vec<Ty>| Ok::<_, String>((c, a));
        let mut keep_witness = |_: &str, _: &str, _: Ty, _: &[Ty]| Ok::<_, String>(Witnessed::Keep);
        let mut keep_dispatch = |_: &str, _: &str| Ok::<_, String>(None);
        let mut keep_describe = |_: Ty| Ok::<_, String>(None);
        let mut convert =
            |value: TExpr, conversion: Conversion| convert_value(sigs, value, conversion).map(Some);
        let substituted = generic.rewrite(
            mangled.clone(),
            &mut ty,
            &mut keep,
            &mut keep_witness,
            &mut keep_dispatch,
            &mut keep_describe,
            &mut convert,
        )?;
        let id = self.funcs.len();
        self.ids.insert(mangled, id);
        self.funcs.push(substituted.clone());
        self.deps.push(Vec::new());
        let (rewritten, direct) = self.resolve(&substituted)?;
        self.funcs[id] = rewritten;
        self.deps[id] = direct;
        Ok(id)
    }
}

fn expand_packs(
    sigs: &Signatures,
    packs: &[(usize, usize)],
    args: &[Ty],
    generic: &TFunc,
) -> Result<TFunc, String> {
    let elements = |element: usize| {
        packs
            .iter()
            .find(|(_, held)| *held == element)
            .and_then(|(pack, _)| sigs.pack_elements(*args.get(*pack)?))
            .unwrap_or_default()
    };
    let substitute = |ty: Ty, element: usize, concrete: Ty| {
        let mut identity: Vec<Ty> = (0..args.len()).map(Ty::Param).collect();
        if let Some(slot) = identity.get_mut(element) {
            *slot = concrete;
        }
        sigs.subst(ty, &identity, &[], 0)
            .map_err(|e| e.message().to_string())
    };
    generic.expand_packs(&elements, &substitute)
}
