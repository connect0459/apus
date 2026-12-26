use super::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Dispatched {
    Chain(Vec<(i64, String)>),
    Witness(usize),
    Show(usize),
    Instance(Box<Descriptor>),
    All(Vec<Dispatched>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Witnessed {
    Keep,
    Call { callee: String, type_args: Vec<Ty> },
    Operator(BinOp),
    Slot(usize),
}

#[derive(Clone, Copy)]
struct Remap {
    start: usize,
    end: usize,
    base: usize,
    bound: (LocalId, LocalId),
}

impl Remap {
    fn apply(self, local: LocalId) -> LocalId {
        let index = local.index();
        if local == self.bound.0 {
            self.bound.1
        } else if (self.start..self.end).contains(&index) {
            LocalId::new(index - self.start + self.base)
        } else {
            local
        }
    }
}

pub(super) struct Rewriter<'a, E> {
    hook: Option<&'a mut dyn LocalHook>,
    remap: Option<Remap>,
    ty: TyMap<'a, E>,
    call: CallMap<'a, E>,
    witness: WitnessMap<'a, E>,
    dispatch: DispatchMap<'a, E>,
    describe: DescribeMap<'a, E>,
    convert: ConvertMap<'a, E>,
}

impl TFunc {
    #[allow(clippy::too_many_arguments)]
    pub fn rewrite<E>(
        &self,
        name: String,
        ty: TyMap<'_, E>,
        call: CallMap<'_, E>,
        witness: WitnessMap<'_, E>,
        dispatch: DispatchMap<'_, E>,
        describe: DescribeMap<'_, E>,
        convert: ConvertMap<'_, E>,
    ) -> Result<TFunc, E> {
        let mut rewriter = Rewriter {
            hook: None,
            remap: None,
            ty,
            call,
            witness,
            dispatch,
            describe,
            convert,
        };
        let ret = (rewriter.ty)(self.ret)?;
        let locals = self
            .locals
            .iter()
            .map(|t| (rewriter.ty)(*t))
            .collect::<Result<Vec<_>, E>>()?;
        let body = rewriter.stmts(&self.body)?;
        Ok(TFunc::new(name, self.param_count, ret, locals, body))
    }
}

impl TFunc {
    pub fn rewrite_locals(
        &self,
        hook: &mut dyn LocalHook,
        locals: Vec<Ty>,
        prologue: Vec<TStmt>,
    ) -> TFunc {
        let mut keep_ty = |t: Ty| Ok::<Ty, std::convert::Infallible>(t);
        let mut keep_call = |c: String, a: Vec<Ty>| Ok::<_, std::convert::Infallible>((c, a));
        let mut keep_witness =
            |_: &str, _: &str, _: Ty, _: &[Ty]| Ok::<_, std::convert::Infallible>(Witnessed::Keep);
        let mut keep_dispatch = |_: &str, _: &str| Ok::<_, std::convert::Infallible>(None);
        let mut keep_describe = |_: Ty| Ok::<_, std::convert::Infallible>(None);
        let mut keep_convert = |_: TExpr, _: Conversion| Ok::<_, std::convert::Infallible>(None);
        let mut rewriter = Rewriter {
            hook: Some(hook),
            remap: None,
            ty: &mut keep_ty,
            call: &mut keep_call,
            witness: &mut keep_witness,
            dispatch: &mut keep_dispatch,
            describe: &mut keep_describe,
            convert: &mut keep_convert,
        };
        let body = match rewriter.stmts(&self.body) {
            Ok(body) => body,
            Err(never) => match never {},
        };
        let body = prologue.into_iter().chain(body).collect();
        TFunc::new(self.name.clone(), self.param_count, self.ret, locals, body)
    }
}

impl<E> Rewriter<'_, E> {
    fn local(&self, local: LocalId) -> LocalId {
        self.remap.map_or(local, |remap| remap.apply(local))
    }

    pub(super) fn stmts(&mut self, stmts: &[TStmt]) -> Result<Vec<TStmt>, E> {
        stmts.iter().map(|s| self.stmt(s)).collect()
    }

    pub(super) fn stmt(&mut self, stmt: &TStmt) -> Result<TStmt, E> {
        let hooked = self.hook.as_deref_mut().and_then(|h| h.stmt(stmt));
        let stmt = hooked.as_ref().unwrap_or(stmt);
        Ok(match stmt {
            TStmt::Let { local, init } => TStmt::Let {
                local: self.local(*local),
                init: self.expr(init)?,
            },
            TStmt::Assign { local, value } => TStmt::Assign {
                local: self.local(*local),
                value: self.expr(value)?,
            },
            TStmt::AssignField {
                local,
                index,
                value,
            } => TStmt::AssignField {
                local: self.local(*local),
                index: *index,
                value: self.expr(value)?,
            },
            TStmt::AssignPath { base, index, value } => TStmt::AssignPath {
                base: self.expr(base)?,
                index: *index,
                value: self.expr(value)?,
            },
            TStmt::Return(value) => TStmt::Return(match value {
                Some(v) => Some(self.expr(v)?),
                None => None,
            }),
            TStmt::If {
                cond,
                then_body,
                else_body,
            } => TStmt::If {
                cond: self.expr(cond)?,
                then_body: self.stmts(then_body)?,
                else_body: self.stmts(else_body)?,
            },
            TStmt::Break(depth) => TStmt::Break(*depth),
            TStmt::Continue(depth) => TStmt::Continue(*depth),
            TStmt::Block(body) => TStmt::Block(self.stmts(body)?),
            TStmt::While { cond, body } => TStmt::While {
                cond: self.expr(cond)?,
                body: self.stmts(body)?,
            },
            TStmt::ForRange {
                local,
                lo,
                hi,
                inclusive,
                body,
            } => TStmt::ForRange {
                local: self.local(*local),
                lo: self.expr(lo)?,
                hi: self.expr(hi)?,
                inclusive: *inclusive,
                body: self.stmts(body)?,
            },
            TStmt::Print(expr) => TStmt::Print(self.expr(expr)?),
            TStmt::PrintPart(expr) => TStmt::PrintPart(self.expr(expr)?),
            TStmt::Fatal(text) => TStmt::Fatal(text.clone()),
            TStmt::FatalText(expr) => TStmt::FatalText(self.expr(expr)?),
            TStmt::Eval(expr) => TStmt::Eval(self.expr(expr)?),
            TStmt::Release(expr) => TStmt::Release(self.expr(expr)?),
            TStmt::Clear(local) => TStmt::Clear(self.local(*local)),
            TStmt::ForPack {
                pack,
                element,
                local,
                locals_start,
                locals_end,
                body,
            } => {
                let moved = self
                    .remap
                    .filter(|remap| (remap.start..remap.end).contains(locals_start))
                    .map_or(0, |remap| remap.base.wrapping_sub(remap.start));
                TStmt::ForPack {
                    pack: self.expr(pack)?,
                    element: *element,
                    local: self.local(*local),
                    locals_start: locals_start.wrapping_add(moved),
                    locals_end: locals_end.wrapping_add(moved),
                    body: self.stmts(body)?,
                }
            }
            TStmt::Free(expr) => TStmt::Free(self.expr(expr)?),
            TStmt::ReleaseUnowned(expr) => TStmt::ReleaseUnowned(self.expr(expr)?),
            TStmt::SetGlobal { name, value } => TStmt::SetGlobal {
                name: name.clone(),
                value: self.expr(value)?,
            },
            TStmt::DropArray { array, elem } => TStmt::DropArray {
                array: self.expr(array)?,
                elem: (self.ty)(*elem)?,
            },
            TStmt::DropTable { table, key, value } => TStmt::DropTable {
                table: self.expr(table)?,
                key: (self.ty)(*key)?,
                value: (self.ty)(*value)?,
            },
        })
    }

    #[inline(never)]
    pub(super) fn witness_expr(
        &mut self,
        protocol: &str,
        method: &str,
        self_ty: Ty,
        method_args: &[Ty],
        args: &[TExpr],
        ret: Ty,
    ) -> Result<TExpr, E> {
        let self_ty = (self.ty)(self_ty)?;
        let ret = (self.ty)(ret)?;
        let method_args = method_args
            .iter()
            .map(|ty| (self.ty)(*ty))
            .collect::<Result<Vec<Ty>, E>>()?;
        let mut args = self.exprs(args)?;
        Ok(
            match (self.witness)(protocol, method, self_ty, &method_args)? {
                Witnessed::Keep => TExpr::Witness {
                    protocol: protocol.to_string(),
                    method: method.to_string(),
                    self_ty,
                    method_args,
                    args,
                    ret,
                },
                Witnessed::Call { callee, type_args } => {
                    let (callee, type_args) = (self.call)(callee, type_args)?;
                    TExpr::Call {
                        callee,
                        type_args,
                        args,
                        ret,
                    }
                }
                Witnessed::Operator(op) => {
                    let rhs = args.pop();
                    let lhs = args.pop();
                    match (lhs, rhs) {
                        (Some(lhs), Some(rhs)) => TExpr::Binary {
                            op: if lhs.ty() == Ty::Double {
                                op.for_double()
                            } else {
                                op
                            },
                            lhs: Box::new(lhs),
                            rhs: Box::new(rhs),
                        },
                        _ => TExpr::Bool(false),
                    }
                }
                Witnessed::Slot(slot) => TExpr::VCall { slot, args, ret },
            },
        )
    }

    #[inline(never)]
    pub(super) fn dispatch_expr(
        &mut self,
        protocol: &str,
        method: &str,
        args: &[TExpr],
        ret: Ty,
    ) -> Result<TExpr, E> {
        let ret = (self.ty)(ret)?;
        let args = self.exprs(args)?;
        let keep = |args: Vec<TExpr>| TExpr::Dispatch {
            protocol: protocol.to_string(),
            method: method.to_string(),
            args,
            ret,
        };
        Ok(match (self.dispatch)(protocol, method)? {
            None => keep(args),
            Some(Dispatched::Show(element)) => TExpr::VCall {
                slot: SHOW_CALL + element,
                args,
                ret,
            },
            Some(Dispatched::Witness(slot)) => TExpr::VCall {
                slot: WITNESS_CALL + slot,
                args,
                ret,
            },
            Some(Dispatched::Instance(_) | Dispatched::All(_)) => keep(args),
            Some(Dispatched::Chain(mut cases)) => {
                let Some((_, last)) = cases.pop() else {
                    return Ok(TExpr::Then {
                        value: Box::new(TExpr::Zero(ret)),
                        after: vec![TStmt::Fatal(format!(
                            "no type conforms to the protocol '{protocol}'\n"
                        ))],
                    });
                };
                let mut renamed = Vec::with_capacity(cases.len());
                for (tag, callee) in cases {
                    renamed.push((tag, (self.call)(callee, Vec::new())?.0));
                }
                TExpr::Virtual {
                    cases: renamed,
                    default: (self.call)(last, Vec::new())?.0,
                    args,
                    ret,
                }
            }
        })
    }

    #[inline(never)]
    pub(super) fn conforms_expr(&mut self, object: &TExpr, protocol: &str) -> Result<TExpr, E> {
        let object = self.expr(object)?;
        let method = if object.ty().is_class() || matches!(object.ty(), Ty::Param(_) | Ty::Assoc(_))
        {
            CONFORMS_METHOD
        } else {
            CONFORMS_NONCLASS
        };
        Ok(match (self.dispatch)(protocol, method)? {
            None => TExpr::Conforms {
                object: Box::new(object),
                protocol: protocol.to_string(),
            },
            Some(test) => conformance_test(object, test),
        })
    }

    pub(super) fn exprs(&mut self, exprs: &[TExpr]) -> Result<Vec<TExpr>, E> {
        exprs.iter().map(|e| self.expr(e)).collect()
    }

    #[inline(never)]
    fn conversion(&mut self, expr: &TExpr) -> Result<TExpr, E> {
        Ok(match expr {
            TExpr::ToExistential(inner, target) => {
                let value = self.expr(inner)?;
                let target = (self.ty)(*target)?;
                match (self.convert)(value.clone(), Conversion::ToExistential { target })? {
                    Some(converted) => converted,
                    None => TExpr::ToExistential(Box::new(value), target),
                }
            }
            TExpr::CastParam(cast) => {
                let held = (self.ty)(cast.value.ty())?;
                let target = (self.ty)(cast.target)?;
                let optional = (self.ty)(cast.optional)?;
                if held.is_class() {
                    self.expr(&cast.runtime)?
                } else {
                    let value = self.expr(&cast.value)?;
                    let conversion = Conversion::Cast {
                        protocol: cast.protocol.clone(),
                        target,
                        optional,
                        forced: cast.forced,
                        checked: cast.checked,
                    };
                    match (self.convert)(value.clone(), conversion)? {
                        Some(converted) => converted,
                        None => TExpr::CastParam(Box::new(CastParam {
                            value,
                            runtime: self.expr(&cast.runtime)?,
                            protocol: cast.protocol.clone(),
                            target,
                            optional,
                            forced: cast.forced,
                            checked: cast.checked,
                        })),
                    }
                }
            }
            other => other.clone(),
        })
    }

    pub(super) fn expr(&mut self, expr: &TExpr) -> Result<TExpr, E> {
        if matches!(expr, TExpr::Local(..) | TExpr::Capture(..))
            && let Some(replaced) = self.hook.as_deref_mut().and_then(|h| h.expr(expr))
        {
            return Ok(replaced);
        }
        Ok(match expr {
            TExpr::Int(_) | TExpr::Double(_) | TExpr::Bool(_) | TExpr::Str(_) | TExpr::Char(_) => {
                expr.clone()
            }
            TExpr::Local(local, ty) => TExpr::Local(self.local(*local), (self.ty)(*ty)?),
            TExpr::Unary { op, expr } => TExpr::Unary {
                op: *op,
                expr: Box::new(self.expr(expr)?),
            },
            TExpr::Binary { op, lhs, rhs } => TExpr::Binary {
                op: *op,
                lhs: Box::new(self.expr(lhs)?),
                rhs: Box::new(self.expr(rhs)?),
            },
            TExpr::Call {
                callee,
                type_args,
                args,
                ret,
            } => {
                let type_args = type_args
                    .iter()
                    .map(|t| (self.ty)(*t))
                    .collect::<Result<Vec<_>, E>>()?;
                let (callee, type_args) = (self.call)(callee.clone(), type_args)?;
                TExpr::Call {
                    callee,
                    type_args,
                    args: self.exprs(args)?,
                    ret: (self.ty)(*ret)?,
                }
            }
            TExpr::Virtual {
                cases,
                default,
                args,
                ret,
            } => {
                let mut renamed = Vec::with_capacity(cases.len());
                for (tag, callee) in cases {
                    renamed.push((*tag, (self.call)(callee.clone(), Vec::new())?.0));
                }
                TExpr::Virtual {
                    cases: renamed,
                    default: (self.call)(default.clone(), Vec::new())?.0,
                    args: self.exprs(args)?,
                    ret: (self.ty)(*ret)?,
                }
            }
            TExpr::Witness {
                protocol,
                method,
                self_ty,
                method_args,
                args,
                ret,
            } => self.witness_expr(protocol, method, *self_ty, method_args, args, *ret)?,
            TExpr::Dispatch {
                protocol,
                method,
                args,
                ret,
            } => self.dispatch_expr(protocol, method, args, *ret)?,
            TExpr::StructInit { ty, args } => TExpr::StructInit {
                ty: (self.ty)(*ty)?,
                args: self.exprs(args)?,
            },
            TExpr::New { ty, args } => {
                let ty = (self.ty)(*ty)?;
                let mut args = self.exprs(args)?;
                if let Some(descriptor) = (self.describe)(ty)?
                    && let Some(slot) = args.get_mut(DESC_SLOT)
                {
                    *slot = TExpr::Descriptor(descriptor);
                }
                TExpr::New { ty, args }
            }
            TExpr::ClassDesc(ty) => {
                let ty = (self.ty)(*ty)?;
                match (self.describe)(ty)? {
                    Some(descriptor) => TExpr::Descriptor(descriptor),
                    None => TExpr::ClassDesc(ty),
                }
            }
            TExpr::Descriptor(_) => expr.clone(),
            TExpr::VCall { slot, args, ret } => TExpr::VCall {
                slot: *slot,
                args: self.exprs(args)?,
                ret: (self.ty)(*ret)?,
            },
            TExpr::Conforms { object, protocol } => self.conforms_expr(object, protocol)?,
            TExpr::InstanceOf { object, class } => TExpr::InstanceOf {
                object: Box::new(self.expr(object)?),
                class: Box::new(self.expr(class)?),
            },
            TExpr::Field { base, index, ty } => TExpr::Field {
                base: Box::new(self.expr(base)?),
                index: *index,
                ty: (self.ty)(*ty)?,
            },
            TExpr::EnumCase { ty, index } => TExpr::EnumCase {
                ty: (self.ty)(*ty)?,
                index: *index,
            },
            TExpr::Zero(ty) => TExpr::Zero((self.ty)(*ty)?),
            TExpr::Retain(inner) => TExpr::Retain(Box::new(self.expr(inner)?)),
            TExpr::Moved(inner) => TExpr::Moved(Box::new(self.expr(inner)?)),
            TExpr::Bind { local, init } => TExpr::Bind {
                local: self.local(*local),
                init: Box::new(self.expr(init)?),
            },
            TExpr::FuncAddr(_) => expr.clone(),
            TExpr::StrOp { op, args } => TExpr::StrOp {
                op: *op,
                args: self.exprs(args)?,
            },
            TExpr::Select {
                cond,
                then,
                otherwise,
                ty,
            } => TExpr::Select {
                cond: Box::new(self.expr(cond)?),
                then: Box::new(self.expr(then)?),
                otherwise: Box::new(self.expr(otherwise)?),
                ty: (self.ty)(*ty)?,
            },
            TExpr::Unwrap { base, ty } => TExpr::Unwrap {
                base: Box::new(self.expr(base)?),
                ty: (self.ty)(*ty)?,
            },
            TExpr::EnvCount(env) => TExpr::EnvCount(Box::new(self.expr(env)?)),
            TExpr::DescName(desc) => TExpr::DescName(Box::new(self.expr(desc)?)),
            TExpr::Retag(inner, ty) => TExpr::Retag(Box::new(self.expr(inner)?), (self.ty)(*ty)?),
            TExpr::ToExistential(..) | TExpr::CastParam(_) => self.conversion(expr)?,
            TExpr::Closure {
                func,
                type_args,
                captures,
                params,
                ret,
                ty,
                ..
            } => {
                let type_args = type_args
                    .iter()
                    .map(|t| (self.ty)(*t))
                    .collect::<Result<Vec<_>, E>>()?;
                let (func, type_args) = (self.call)(func.clone(), type_args)?;
                let (drop, _) =
                    (self.call)("$envdrop".to_string(), vec![Ty::Int; captures.len() + 1])?;
                TExpr::Closure {
                    func,
                    type_args,
                    captures: captures
                        .iter()
                        .map(|c| self.expr(c))
                        .collect::<Result<Vec<_>, E>>()?,
                    params: params
                        .iter()
                        .map(|t| (self.ty)(*t))
                        .collect::<Result<Vec<_>, E>>()?,
                    ret: (self.ty)(*ret)?,
                    ty: (self.ty)(*ty)?,
                    drop,
                }
            }
            TExpr::CallValue {
                func,
                args,
                params,
                ret,
            } => TExpr::CallValue {
                func: Box::new(self.expr(func)?),
                args: args
                    .iter()
                    .map(|a| self.expr(a))
                    .collect::<Result<Vec<_>, E>>()?,
                params: params
                    .iter()
                    .map(|t| (self.ty)(*t))
                    .collect::<Result<Vec<_>, E>>()?,
                ret: (self.ty)(*ret)?,
            },
            TExpr::EnvCell { env, index, ty } => TExpr::EnvCell {
                env: Box::new(self.expr(env)?),
                index: *index,
                ty: (self.ty)(*ty)?,
            },
            TExpr::GlobalCell { name, ty } => TExpr::GlobalCell {
                name: name.clone(),
                ty: (self.ty)(*ty)?,
            },
            TExpr::Capture(local, ty) => TExpr::Capture(self.local(*local), (self.ty)(*ty)?),
            TExpr::HashMix { acc, value } => TExpr::HashMix {
                acc: Box::new(self.expr(acc)?),
                value: Box::new(self.expr(value)?),
            },
            TExpr::DictOp {
                op,
                key,
                value,
                args,
                ty,
                ..
            } => {
                let key = (self.ty)(*key)?;
                let value = (self.ty)(*value)?;
                let inline = matches!(key, Ty::Int | Ty::Bool | Ty::Char | Ty::Str | Ty::Enum(_));
                let (hash, equal) = if inline || key.is_param_like() {
                    (String::new(), String::new())
                } else {
                    (
                        (self.call)("$hash".to_string(), vec![key])?.0,
                        (self.call)("$equal".to_string(), vec![key])?.0,
                    )
                };
                TExpr::DictOp {
                    op: *op,
                    key,
                    value,
                    hash,
                    equal,
                    args: args
                        .iter()
                        .map(|a| self.expr(a))
                        .collect::<Result<Vec<_>, E>>()?,
                    ty: (self.ty)(*ty)?,
                }
            }
            TExpr::Then { value, after } => TExpr::Then {
                value: Box::new(self.expr(value)?),
                after: self.stmts(after)?,
            },
            TExpr::ArrayOp { op, elem, args, ty } => TExpr::ArrayOp {
                op: *op,
                elem: (self.ty)(*elem)?,
                args: args
                    .iter()
                    .map(|a| self.expr(a))
                    .collect::<Result<Vec<_>, E>>()?,
                ty: (self.ty)(*ty)?,
            },
            TExpr::RetainUnowned(inner) => TExpr::RetainUnowned(Box::new(self.expr(inner)?)),
            TExpr::LoadUnowned(inner) => TExpr::LoadUnowned(Box::new(self.expr(inner)?)),
            TExpr::RetainWeak(inner) => TExpr::RetainWeak(Box::new(self.expr(inner)?)),
            TExpr::LoadWeak(inner) => TExpr::LoadWeak(Box::new(self.expr(inner)?)),
        })
    }
}

/// The concrete types behind one element parameter of a pack, and how a type that
/// mentions the parameter reads for each of them.
pub type ElementTypes<'a> = &'a dyn Fn(usize) -> Vec<Ty>;

/// Replaces the parameter `element` by the given type.
pub type ElementSubstitution<'a> = &'a dyn Fn(Ty, usize, Ty) -> Result<Ty, String>;

struct PackUnroll<'a> {
    locals: Vec<Ty>,
    elements: ElementTypes<'a>,
    substitute: ElementSubstitution<'a>,
    failure: Option<String>,
}

impl PackUnroll<'_> {
    fn copy(
        &mut self,
        element: usize,
        ty: Ty,
        local: LocalId,
        range: (usize, usize),
        body: &[TStmt],
    ) -> Result<(LocalId, Vec<TStmt>), String> {
        let (start, end) = range;
        let base = self.locals.len();
        for index in start..end {
            let local = (self.substitute)(self.locals[index], element, ty)?;
            self.locals.push(local);
        }
        let bound = if (start..end).contains(&local.index()) {
            LocalId::new(local.index() - start + base)
        } else {
            let held = (self.substitute)(self.locals[local.index()], element, ty)?;
            self.locals.push(held);
            LocalId::new(self.locals.len() - 1)
        };
        let substitute = self.substitute;
        let mut map_ty = |t: Ty| substitute(t, element, ty);
        let mut call = |callee: String, args: Vec<Ty>| {
            let args = args
                .into_iter()
                .map(|arg| substitute(arg, element, ty))
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, String>((callee, args))
        };
        let mut witness = |_: &str, _: &str, _: Ty, _: &[Ty]| Ok::<_, String>(Witnessed::Keep);
        let mut dispatch = |_: &str, _: &str| Ok::<_, String>(None);
        let mut describe = |_: Ty| Ok::<_, String>(None);
        let mut convert = |_: TExpr, _: Conversion| Ok::<_, String>(None);
        let remap = Remap {
            start,
            end,
            base,
            bound: (local, bound),
        };
        let mut rewriter = Rewriter {
            hook: None,
            remap: Some(remap),
            ty: &mut map_ty,
            call: &mut call,
            witness: &mut witness,
            dispatch: &mut dispatch,
            describe: &mut describe,
            convert: &mut convert,
        };
        Ok((bound, rewriter.stmts(body)?))
    }

    fn unroll(&mut self, stmt: &TStmt) -> Result<Option<TStmt>, String> {
        let TStmt::ForPack {
            pack,
            element,
            local,
            locals_start,
            locals_end,
            body,
        } = stmt
        else {
            return Ok(None);
        };
        let counter = LocalId::new(self.locals.len());
        self.locals.push(Ty::Int);
        let types = (self.elements)(*element);
        let count = types.len();
        let mut chain = Vec::new();
        for (index, ty) in types.into_iter().enumerate().rev() {
            let range = (*locals_start, *locals_end);
            let (bound, copied) = self.copy(*element, ty, *local, range, body)?;
            let value = TStmt::Let {
                local: bound,
                init: TExpr::Field {
                    base: Box::new(pack.clone()),
                    index,
                    ty,
                },
            };
            let position = i64::try_from(index).map_err(|e| e.to_string())?;
            chain = vec![TStmt::If {
                cond: TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Local(counter, Ty::Int)),
                    rhs: Box::new(TExpr::Int(position)),
                },
                then_body: std::iter::once(value).chain(copied).collect(),
                else_body: chain,
            }];
        }
        self.locals[*locals_start..*locals_end].fill(Ty::Int);
        self.locals[local.index()] = Ty::Int;
        Ok(Some(TStmt::ForRange {
            local: counter,
            lo: TExpr::Int(0),
            hi: TExpr::Int(i64::try_from(count).map_err(|e| e.to_string())?),
            inclusive: false,
            body: chain,
        }))
    }
}

impl LocalHook for PackUnroll<'_> {
    fn expr(&mut self, _: &TExpr) -> Option<TExpr> {
        None
    }

    fn stmt(&mut self, stmt: &TStmt) -> Option<TStmt> {
        match self.unroll(stmt) {
            Ok(replacement) => replacement,
            Err(failure) => {
                self.failure = Some(failure);
                None
            }
        }
    }
}

impl TFunc {
    /// Replaces every loop over a parameter pack by one copy of its body per element.
    pub fn expand_packs(
        &self,
        elements: ElementTypes<'_>,
        substitute: ElementSubstitution<'_>,
    ) -> Result<TFunc, String> {
        let mut unroll = PackUnroll {
            locals: self.locals.clone(),
            elements,
            substitute,
            failure: None,
        };
        let expanded = self.rewrite_locals(&mut unroll, Vec::new(), Vec::new());
        match unroll.failure {
            Some(failure) => Err(failure),
            None => Ok(TFunc::new(
                expanded.name,
                expanded.param_count,
                expanded.ret,
                unroll.locals,
                expanded.body,
            )),
        }
    }
}

/// Whether `object`, which every test after the first reads again from the local
/// it was bound to, passes the test.
fn conformance_test(object: TExpr, test: Dispatched) -> TExpr {
    let held = match &object {
        TExpr::Bind { local, init } => Some((*local, init.ty())),
        TExpr::Local(local, ty) => Some((*local, *ty)),
        _ => None,
    };
    let again = |fallback: &TExpr| match held {
        Some((local, ty)) => TExpr::Local(local, ty),
        None => fallback.clone(),
    };
    let both = |op: BinOp, lhs: TExpr, rhs: TExpr| TExpr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    };
    match test {
        Dispatched::Witness(slot) => TExpr::InstanceOf {
            object: Box::new(object),
            class: Box::new(TExpr::Int(-1 - i64::try_from(slot).unwrap_or(0))),
        },
        Dispatched::Instance(descriptor) => TExpr::InstanceOf {
            object: Box::new(object),
            class: Box::new(TExpr::Descriptor(descriptor)),
        },
        Dispatched::Chain(cases) => {
            let tag = |object: TExpr, tag: i64| {
                let read = TExpr::Field {
                    base: Box::new(object),
                    index: TAG_SLOT,
                    ty: Ty::Int,
                };
                both(BinOp::Eq, read, TExpr::Int(tag))
            };
            let rest = again(&object);
            let mut tags = cases.into_iter().map(|(tag, _)| tag);
            let first = tag(object, tags.next().unwrap_or(-2));
            tags.fold(first, |test, next| {
                both(BinOp::Or, test, tag(rest.clone(), next))
            })
        }
        Dispatched::All(tests) => {
            let rest = again(&object);
            let mut tests = tests.into_iter();
            let Some(first) = tests.next() else {
                return TExpr::Bool(true);
            };
            let first = conformance_test(object, first);
            tests.fold(first, |all, next| {
                both(BinOp::And, all, conformance_test(rest.clone(), next))
            })
        }
        Dispatched::Show(_) => TExpr::Bool(false),
    }
}
