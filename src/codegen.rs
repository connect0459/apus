use std::collections::HashMap;
use std::sync::Arc;

use cranelift_codegen::Context;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::immediates::Imm64;
use cranelift_codegen::ir::{
    AbiParam, Block, BlockArg, ExtFuncData, ExternalName, FuncRef, GlobalValue, GlobalValueData,
    InstBuilder, MemFlagsData, Signature, StackSlotData, StackSlotKind, TrapCode, Type,
    UserExternalName, Value, types,
};
use cranelift_codegen::isa::TargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{
    DataDescription, DataId, FuncId, Linkage, Module, ModuleReloc, ModuleRelocTarget,
    default_libcall_names,
};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::ast::{BinOp, UnaryOp};
use crate::entry::{EntryReloc, FuncEntry, Literal, SymbolRef};
use crate::hash::Fnv1a;
use crate::items::TOP_LEVEL;
use crate::sigs::{
    ARRAY_BUFFER, ARRAY_CAPACITY, ARRAY_COUNT, DICT_CAPACITY, DICT_COUNT, DICT_ENTRIES, DICT_TABLE,
    DICT_USED,
};
use crate::tir::{
    ArrayOp, DESC_METHODS, DESC_NAME, DESC_PARENT, DESC_SHOW, DESC_SLOT, DESC_WITNESS, Descriptor,
    DictOp, HEADER_SLOTS, RC_SLOT, SHOW_CALL, StrOp, TAG_SLOT, TExpr, TFunc, TStmt, TStruct,
    UNOWNED_SLOT, WITNESS_CALL,
};
use crate::types::{StructId, Ty};

mod arrays;
mod calls;
mod destroy;
mod expressions;
mod memory;
mod output;
mod refcount;
mod statements;
mod string_helpers;
mod strings;
mod table;

const VARIADIC_PADDING: usize = 7;
const FIELD_SIZE: u32 = 8;
const ELEMENT_SIZE: i64 = 8;
const UNREACHABLE: TrapCode = TrapCode::unwrap_user(1);
const UNOWNED_DEAD: TrapCode = TrapCode::unwrap_user(2);
const UNWRAPPED_NIL: TrapCode = TrapCode::unwrap_user(3);
const INDEX_OUT_OF_RANGE: TrapCode = TrapCode::unwrap_user(4);
const MIN_ARRAY_CAPACITY: i64 = 4;
const NAMESPACE_FUNC: u32 = 0;
const NAMESPACE_DATA: u32 = 1;
pub const ENTRY_SYMBOL: &str = "apus_main";
const STRING_HEADER: usize = 16;
const STRING_RC: i32 = -16;
const STRING_LEN: i32 = -8;
const IMMORTAL: i64 = i64::MIN;
const RUNTIME_FORMAT_INT: &str = "apus_format_int";
const RUNTIME_FORMAT_PLAIN: &str = "apus_format_plain";
const RUNTIME_FORMAT_TEXT: &str = "apus_format_text";
const RUNTIME_FORMAT_EXP: &str = "apus_format_exp";
const INT_BUFFER: i64 = 32;
const DOUBLE_BUFFER: i64 = 48;
const SNPRINTF_PADDING: usize = 5;
const RUNTIME_TRUE: &str = "apus_true";
const RUNTIME_FALSE: &str = "apus_false";
const GLOBAL_PREFIX: &str = "apus_global_";

fn global_symbol(name: &str) -> String {
    format!("{GLOBAL_PREFIX}{name}")
}

const RUNTIME_DATA: [(&str, &[u8]); 6] = [
    (RUNTIME_FORMAT_EXP, b"%.*e\0"),
    (RUNTIME_FORMAT_INT, b"%ld\n\0"),
    (RUNTIME_FORMAT_PLAIN, b"%ld\0"),
    (RUNTIME_FORMAT_TEXT, b"%s\0"),
    (RUNTIME_TRUE, b"true\0"),
    (RUNTIME_FALSE, b"false\0"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct CodegenError {
    message: String,
}

impl CodegenError {
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl<E: std::fmt::Display> From<E> for CodegenError {
    fn from(error: E) -> Self {
        Self {
            message: error.to_string(),
        }
    }
}

type GResult<T> = Result<T, CodegenError>;

pub fn symbol(name: &str) -> String {
    format!("apus_{name}")
}

pub fn compile(funcs: &[TFunc], structs: &[TStruct]) -> GResult<Vec<u8>> {
    let backend = Backend::new()?;
    let entries = funcs
        .iter()
        .map(|func| backend.compile_function(func, structs))
        .collect::<GResult<Vec<_>>>()?;
    backend.assemble(&entries)
}

pub const LIBC_IMPORTS: [&str; 14] = [
    "printf", "puts", "malloc", "realloc", "memmove", "free", "fflush", "write", "memcpy",
    "memcmp", "memmem", "snprintf", "strlen", "strtod",
];

pub struct Backend {
    isa: Arc<dyn TargetIsa>,
}

impl Backend {
    pub fn new() -> GResult<Self> {
        let mut flags = settings::builder();
        flags.set("opt_level", "none")?;
        flags.set("is_pic", "true")?;
        let isa = cranelift_native::builder()?.finish(settings::Flags::new(flags))?;
        Ok(Self { isa })
    }

    pub fn compile_function(&self, func: &TFunc, structs: &[TStruct]) -> GResult<FuncEntry> {
        let mut ctx = Context::new();
        let mut builder_ctx = FunctionBuilderContext::new();
        self.compile_with(&mut ctx, &mut builder_ctx, func, structs)
    }

    pub fn compile_many(
        &self,
        funcs: &[&TFunc],
        structs: &[TStruct],
        threads: usize,
    ) -> GResult<Vec<FuncEntry>> {
        let threads = threads.clamp(1, funcs.len().max(1));
        if threads == 1 {
            return self.compile_chunk(funcs, structs);
        }
        let chunk_size = funcs.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = funcs
                .chunks(chunk_size)
                .map(|chunk| {
                    std::thread::Builder::new()
                        .stack_size(crate::limits::STACK_SIZE)
                        .spawn_scoped(scope, move || self.compile_chunk(chunk, structs))
                        .map_err(|e| CodegenError::from(format!("cannot start a thread: {e}")))
                })
                .collect::<GResult<Vec<_>>>()?;
            let mut entries = Vec::with_capacity(funcs.len());
            for handle in handles {
                let chunk = handle
                    .join()
                    .map_err(|_| CodegenError::from("a compilation thread panicked"))??;
                entries.extend(chunk);
            }
            Ok(entries)
        })
    }

    fn compile_chunk(&self, funcs: &[&TFunc], structs: &[TStruct]) -> GResult<Vec<FuncEntry>> {
        let mut ctx = Context::new();
        let mut builder_ctx = FunctionBuilderContext::new();
        funcs
            .iter()
            .map(|func| self.compile_with(&mut ctx, &mut builder_ctx, func, structs))
            .collect()
    }

    fn compile_with(
        &self,
        ctx: &mut Context,
        builder_ctx: &mut FunctionBuilderContext,
        func: &TFunc,
        structs: &[TStruct],
    ) -> GResult<FuncEntry> {
        ctx.clear();
        let call_conv = self.isa.default_call_conv();
        ctx.func.signature = signature(call_conv, func.param_types(), func.ret());
        let (symbols, literals) = emit_function(&*self.isa, ctx, builder_ctx, structs, func)?;
        self.finish_entry(ctx, symbol(func.name()), symbols, literals)
    }

    fn finish_entry(
        &self,
        ctx: &mut Context,
        name: String,
        symbols: Vec<SymbolRef>,
        literals: Vec<Literal>,
    ) -> GResult<FuncEntry> {
        ctx.compile(&*self.isa, &mut ControlPlane::default())
            .map_err(|e| CodegenError::from(format!("{:?}", e.inner)))?;
        let compiled = ctx
            .compiled_code()
            .ok_or_else(|| CodegenError::from("compilation produced no code"))?;
        let alignment = u64::from(compiled.buffer.min_alignment);
        let code = compiled.buffer.data().to_vec();
        let relocs = compiled
            .buffer
            .relocs()
            .iter()
            .map(|reloc| entry_reloc(reloc, &ctx.func, &symbols))
            .collect::<GResult<Vec<_>>>()?;
        Ok(FuncEntry::new(name, alignment, code, relocs, literals))
    }

    pub fn assemble(&self, program: &[FuncEntry]) -> GResult<Vec<u8>> {
        let destroy = self.destroy_entry()?;
        let entries: Vec<&FuncEntry> = program.iter().chain(std::iter::once(&destroy)).collect();
        let builder = ObjectBuilder::new(self.isa.clone(), "apus", default_libcall_names())?;
        let mut module = ObjectModule::new(builder);
        let mut funcs: HashMap<String, FuncId> = HashMap::new();
        let mut data: HashMap<String, DataId> = HashMap::new();
        let placeholder = module.make_signature();
        for name in LIBC_IMPORTS {
            let id = module.declare_function(name, Linkage::Import, &placeholder)?;
            funcs.insert(name.to_string(), id);
        }
        for (name, bytes) in RUNTIME_DATA {
            data.insert(name.to_string(), define_text(&mut module, name, bytes)?);
        }
        for entry in entries.iter() {
            let id = module.declare_function(entry.symbol(), Linkage::Export, &placeholder)?;
            funcs.insert(entry.symbol().to_string(), id);
        }
        for entry in entries.iter() {
            for reloc in entry.relocs() {
                if let SymbolRef::Data(name) = reloc.target()
                    && name.starts_with(GLOBAL_PREFIX)
                    && !data.contains_key(name)
                {
                    let id = module.declare_data(name, Linkage::Local, true, false)?;
                    let mut slot = DataDescription::new();
                    slot.define_zeroinit(8);
                    slot.set_align(8);
                    module.define_data(id, &slot)?;
                    data.insert(name.clone(), id);
                }
            }
        }
        let mut pending: Vec<(DataId, &Literal)> = Vec::new();
        for entry in entries.iter() {
            for literal in entry.literals() {
                if !data.contains_key(literal.name()) {
                    let writable = !literal.relocs().is_empty();
                    let id =
                        module.declare_data(literal.name(), Linkage::Local, writable, false)?;
                    data.insert(literal.name().to_string(), id);
                    pending.push((id, literal));
                }
            }
        }
        for (id, literal) in pending {
            let mut description = DataDescription::new();
            description.define(literal.bytes().to_vec().into_boxed_slice());
            description.set_align(8);
            for (offset, target) in literal.relocs() {
                match target {
                    SymbolRef::Func(name) => {
                        let func = *funcs.get(name).ok_or_else(|| {
                            CodegenError::from(format!("unresolved function '{name}'"))
                        })?;
                        let func_ref = module.declare_func_in_data(func, &mut description);
                        description.write_function_addr(*offset, func_ref);
                    }
                    SymbolRef::Data(name) => {
                        let target = *data.get(name).ok_or_else(|| {
                            CodegenError::from(format!("unresolved data '{name}'"))
                        })?;
                        let value = module.declare_data_in_data(target, &mut description);
                        description.write_data_addr(*offset, value, 0);
                    }
                }
            }
            module.define_data(id, &description)?;
        }
        for entry in entries.iter() {
            let relocs = entry
                .relocs()
                .iter()
                .map(|r| module_reloc(r, &funcs, &data))
                .collect::<GResult<Vec<_>>>()?;
            module.define_function_bytes(
                funcs[entry.symbol()],
                entry.alignment(),
                entry.code(),
                &relocs,
            )?;
        }
        define_entry(&mut module, &self.isa, &funcs)?;
        Ok(module.finish().emit()?)
    }
}

fn module_reloc(
    reloc: &EntryReloc,
    funcs: &HashMap<String, FuncId>,
    data: &HashMap<String, DataId>,
) -> GResult<ModuleReloc> {
    let name = match reloc.target() {
        SymbolRef::Func(name) => {
            let id = funcs
                .get(name)
                .ok_or_else(|| CodegenError::from(format!("unresolved function '{name}'")))?;
            ModuleRelocTarget::user(NAMESPACE_FUNC, id.as_u32())
        }
        SymbolRef::Data(name) => {
            let id = data
                .get(name)
                .ok_or_else(|| CodegenError::from(format!("unresolved data '{name}'")))?;
            ModuleRelocTarget::user(NAMESPACE_DATA, id.as_u32())
        }
    };
    Ok(ModuleReloc {
        offset: reloc.offset(),
        kind: reloc.kind(),
        name,
        addend: reloc.addend(),
    })
}

fn entry_reloc(
    reloc: &cranelift_codegen::MachReloc,
    func: &cranelift_codegen::ir::Function,
    symbols: &[SymbolRef],
) -> GResult<EntryReloc> {
    let module_reloc = ModuleReloc::from_mach_reloc(reloc, func, FuncId::from_u32(0));
    let ModuleRelocTarget::User { index, .. } = module_reloc.name else {
        return Err(CodegenError::from("unsupported relocation target"));
    };
    let target = symbols
        .get(index as usize)
        .cloned()
        .ok_or_else(|| CodegenError::from("relocation refers to an unknown symbol"))?;
    Ok(EntryReloc::new(
        module_reloc.offset,
        module_reloc.kind,
        target,
        module_reloc.addend,
    ))
}

fn clif_type(ty: Ty) -> Option<Type> {
    match ty {
        Ty::Int
        | Ty::Double
        | Ty::Str
        | Ty::Char
        | Ty::Struct(_)
        | Ty::Class(_)
        | Ty::Enum(_)
        | Ty::Func(_) => Some(types::I64),
        Ty::Bool => Some(types::I8),
        Ty::Void | Ty::Param(_) | Ty::Assoc(_) | Ty::Tag(_) => None,
    }
}

fn slot_type(ty: Ty) -> Option<Type> {
    if ty == Ty::Void {
        Some(types::I64)
    } else {
        clif_type(ty)
    }
}

fn return_type(ret: Ty) -> Option<Type> {
    if ret.is_struct() {
        None
    } else {
        clif_type(ret)
    }
}

fn signature(call_conv: cranelift_codegen::isa::CallConv, params: &[Ty], ret: Ty) -> Signature {
    let mut sig = Signature::new(call_conv);
    if ret.is_struct() {
        sig.params.push(AbiParam::new(types::I64));
    }
    sig.params.extend(
        params
            .iter()
            .filter_map(|t| slot_type(*t))
            .map(AbiParam::new),
    );
    sig.returns.extend(return_type(ret).map(AbiParam::new));
    sig
}

fn define_text(module: &mut ObjectModule, name: &str, bytes: &[u8]) -> GResult<DataId> {
    let id = module.declare_data(name, Linkage::Local, false, false)?;
    let mut data = DataDescription::new();
    data.define(bytes.to_vec().into_boxed_slice());
    data.set_align(8);
    module.define_data(id, &data)?;
    Ok(id)
}

#[derive(Default)]
struct Symbols {
    table: Vec<SymbolRef>,
    funcs: HashMap<String, FuncRef>,
    data: HashMap<String, GlobalValue>,
}

fn emit_function(
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    builder_ctx: &mut FunctionBuilderContext,
    structs: &[TStruct],
    func: &TFunc,
) -> GResult<(Vec<SymbolRef>, Vec<Literal>)> {
    let target = isa.frontend_config();
    let mut builder = FunctionBuilder::new(&mut ctx.func, builder_ctx);
    let entry = builder.create_block();
    builder.append_block_params_for_function_params(entry);
    builder.switch_to_block(entry);
    let vars: Vec<Variable> = func
        .locals()
        .iter()
        .map(|ty| slot_type(*ty).map(|t| builder.declare_var(t)))
        .collect::<Option<_>>()
        .ok_or_else(|| CodegenError::from("a local variable has no representable type"))?;
    let mut params = builder.block_params(entry).to_vec();
    let sret = if func.ret().is_struct() {
        Some(params.remove(0))
    } else {
        None
    };
    let param_count = params.len();
    for (var, value) in vars.iter().zip(params) {
        builder.def_var(*var, value);
    }
    for (var, ty) in vars.iter().zip(func.locals()).skip(param_count) {
        if matches!(
            ty,
            Ty::Class(_) | Ty::Struct(_) | Ty::Str | Ty::Func(_) | Ty::Void
        ) {
            let zero = builder.ins().iconst(types::I64, 0);
            builder.def_var(*var, zero);
        }
    }
    let mut emitter = Emitter {
        call_conv: isa.default_call_conv(),
        structs,
        builder,
        vars,
        local_types: func.locals().to_vec(),
        ret: func.ret(),
        sret,
        symbols: Symbols::default(),
        literals: Vec::new(),
        jumps: Vec::new(),
    };
    let terminated = emitter.stmts(func.body())?;
    if !terminated {
        if func.ret() == Ty::Void {
            emitter.builder.ins().return_(&[]);
        } else {
            emitter.builder.ins().trap(UNREACHABLE);
        }
    }
    emitter.builder.seal_all_blocks();
    let Emitter {
        builder,
        symbols,
        literals,
        ..
    } = emitter;
    builder.finalize(target);
    Ok((symbols.table, literals))
}

struct Emitter<'a, 'f> {
    call_conv: cranelift_codegen::isa::CallConv,
    structs: &'a [TStruct],
    builder: FunctionBuilder<'f>,
    vars: Vec<Variable>,
    local_types: Vec<Ty>,
    ret: Ty,
    sret: Option<Value>,
    symbols: Symbols,
    literals: Vec<Literal>,
    jumps: Vec<JumpBlocks>,
}

struct JumpBlocks {
    exit: Block,
    next: Option<Block>,
    exit_used: bool,
    next_used: bool,
}

fn field_offset(index: usize) -> i32 {
    i32::try_from(index).map_or(i32::MAX, |i| i.saturating_mul(FIELD_SIZE as i32))
}

fn comparison(op: BinOp) -> Option<IntCC> {
    match op {
        BinOp::Eq | BinOp::Is => Some(IntCC::Equal),
        BinOp::Ne | BinOp::IsNot => Some(IntCC::NotEqual),
        BinOp::Lt => Some(IntCC::SignedLessThan),
        BinOp::Gt => Some(IntCC::SignedGreaterThan),
        BinOp::Le => Some(IntCC::SignedLessThanOrEqual),
        BinOp::Ge => Some(IntCC::SignedGreaterThanOrEqual),
        _ => None,
    }
}

fn define_entry(
    module: &mut ObjectModule,
    isa: &Arc<dyn TargetIsa>,
    funcs: &HashMap<String, FuncId>,
) -> GResult<()> {
    let main_id = *funcs
        .get(&symbol(TOP_LEVEL))
        .or_else(|| funcs.get(ENTRY_SYMBOL))
        .ok_or_else(|| CodegenError::from("no 'main' function"))?;
    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I32));
    let entry_id = module.declare_function("main", Linkage::Export, &sig)?;
    let mut ctx = Context::new();
    ctx.func.signature = sig;
    let mut builder_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
    let block = builder.create_block();
    builder.switch_to_block(block);
    let callee = module.declare_func_in_func(main_id, builder.func);
    builder.ins().call(callee, &[]);
    let status = builder.ins().iconst(types::I32, 0);
    builder.ins().return_(&[status]);
    builder.seal_all_blocks();
    builder.finalize(isa.frontend_config());
    module.define_function(entry_id, &mut ctx)?;
    Ok(())
}
