#include "postgres.h"
#include "fmgr.h"
#include "utils/builtins.h"
#include "utils/uuid.h"
#include "utils/numeric.h"
#include "catalog/pg_type.h"

PG_MODULE_MAGIC;

extern Datum numeric_in(PG_FUNCTION_ARGS);

PG_FUNCTION_INFO_V1(genoid_c_is_v8);
PG_FUNCTION_INFO_V1(genoid_c_bits);

static void
check_range(int32 start, int32 len)
{
    if (len <= 0 || len > 64 || start < 0 || start + len > 128)
        ereport(ERROR, (errcode(ERRCODE_INVALID_PARAMETER_VALUE),
                        errmsg("genoid.bits: invalid bit range")));
}

Datum
genoid_c_is_v8(PG_FUNCTION_ARGS)
{
    pg_uuid_t *uuid = DatumGetUUIDP(PG_GETARG_DATUM(0));
    bool ok = ((uuid->data[6] >> 4) == 8) && ((uuid->data[8] >> 6) == 2);
    PG_RETURN_BOOL(ok);
}

Datum
genoid_c_bits(PG_FUNCTION_ARGS)
{
    pg_uuid_t *uuid = DatumGetUUIDP(PG_GETARG_DATUM(0));
    int32 start = PG_GETARG_INT32(1);
    int32 len = PG_GETARG_INT32(2);
    uint64 result = 0;
    int32 i;

    check_range(start, len);
    for (i = 0; i < len; i++)
    {
        int32 pos = start + i;
        int32 byte = uuid->data[pos / 8];
        int32 bit = (byte >> (7 - (pos % 8))) & 1;
        result = (result << 1) | (uint64) bit;
    }
    if (len < 64)
    {
        PG_RETURN_NUMERIC(int64_to_numeric((int64) result));
    }
    {
        char buf[32];
        snprintf(buf, sizeof(buf), "%llu", result);
        PG_RETURN_DATUM(DirectFunctionCall3(numeric_in, CStringGetDatum(buf),
                                            ObjectIdGetDatum(NUMERICOID),
                                            Int32GetDatum(-1)));
    }
}

#include "access/stratnum.h"
#include "catalog/namespace.h"
#include "catalog/pg_opfamily.h"
#include "nodes/makefuncs.h"
#include "nodes/nodeFuncs.h"
#include "nodes/nodes.h"
#include "nodes/primnodes.h"
#include "optimizer/planner.h"
#include "utils/builtins.h"
#include "utils/fmgrprotos.h"
#include "utils/guc.h"
#include "utils/lsyscache.h"
#include "utils/syscache.h"

/*
 * Planner hook: rewrite prefix predicates genoid.bits(id, 0, L) <cmp> V
 * into primary-key ranges on id. Bits are extracted MSB-first, so numeric
 * order on the prefix matches memcmp order on the UUID bytes:
 *   bits = V  <=>  id >= lo(V) AND id < hi(V)
 *   bits >= V <=>  id >= lo(V)        bits > V  <=>  id >= hi(V)
 *   bits <= V <=>  id < hi(V)         bits < V  <=>  id < lo(V)
 * where lo(V) = V << (128-L) and hi(V) = (V+1) << (128-L). Non-prefix
 * fields are left for expression indexes. shortcut: only len <= 63 is
 * rewritten (value must fit int64), upgrade if wider prefixes are needed.
 */
static planner_hook_type prev_planner_hook = NULL;
static bool genoid_planner_rewrite = true;
static bool oids_resolved = false;
static Oid genoid_nsp = InvalidOid;
static Oid uuid_ge_op = InvalidOid;
static Oid uuid_lt_op = InvalidOid;
static Oid proc_uuid_ge = InvalidOid;
static Oid proc_uuid_lt = InvalidOid;

static Oid
lookup_uuid_opfamily(void)
{
    Oid btree = get_am_oid("btree", false);
    Oid nsp = get_namespace_oid("pg_catalog", false);
    HeapTuple tup = SearchSysCache3(OPFAMILYAMNAMENSP,
                                    ObjectIdGetDatum(btree),
                                    CStringGetDatum("uuid_ops"),
                                    ObjectIdGetDatum(nsp));
    Oid fam = InvalidOid;

    if (HeapTupleIsValid(tup))
    {
        fam = ((Form_pg_opfamily) GETSTRUCT(tup))->oid;
        ReleaseSysCache(tup);
    }
    return fam;
}

static void
resolve_oids(void)
{
    Oid fam;

    if (oids_resolved)
        return;
    genoid_nsp = get_namespace_oid("genoid", true);
    fam = lookup_uuid_opfamily();
    if (OidIsValid(fam))
    {
        uuid_ge_op = get_opfamily_member(fam, UUIDOID, UUIDOID,
                                         BTGreaterEqualStrategyNumber);
        uuid_lt_op = get_opfamily_member(fam, UUIDOID, UUIDOID,
                                         BTLessStrategyNumber);
        if (OidIsValid(uuid_ge_op))
            proc_uuid_ge = get_opcode(uuid_ge_op);
        if (OidIsValid(uuid_lt_op))
            proc_uuid_lt = get_opcode(uuid_lt_op);
    }
    oids_resolved = true;
}

static Var *
copy_var_uuid(Var *v)
{
    Var *c = copyObject(v);

    c->vartype = UUIDOID;
    c->vartypmod = -1;
    c->varcollid = InvalidOid;
    return c;
}

static Const *
make_uuid_const(uint64 hi, uint64 lo)
{
    pg_uuid_t *u = palloc(sizeof(pg_uuid_t));
    int i;

    for (i = 0; i < 8; i++)
        u->data[i] = (unsigned char) (hi >> (56 - 8 * i));
    for (i = 0; i < 8; i++)
        u->data[8 + i] = (unsigned char) (lo >> (56 - 8 * i));
    return makeConst(UUIDOID, -1, InvalidOid, 16, UUIDPGetDatum(u), false, true);
}

static OpExpr *
make_uuid_op(Oid opno, Oid proc, Var *var, Const *konst)
{
    OpExpr *op = makeNode(OpExpr);

    op->opno = opno;
    op->opfuncid = proc;
    op->opresulttype = BOOLOID;
    op->opretset = false;
    op->opcollid = InvalidOid;
    op->inputcollid = InvalidOid;
    op->args = list_make2(var, konst);
    op->location = -1;
    return op;
}

static Node *
and_nodes(Node *a, Node *b)
{
    BoolExpr *be = makeNode(BoolExpr);

    be->boolop = AND_EXPR;
    be->args = list_make2(a, b);
    be->location = -1;
    return (Node *) be;
}

/* comparison codes: 0 eq, 1 lt, 2 le, 3 gt, 4 ge */
static int
numeric_cmp_code(Oid funcid)
{
    const char *name = get_func_name(funcid);

    if (!name)
        return -1;
    if (strcmp(name, "numeric_eq") == 0)
        return 0;
    if (strcmp(name, "numeric_lt") == 0)
        return 1;
    if (strcmp(name, "numeric_le") == 0)
        return 2;
    if (strcmp(name, "numeric_gt") == 0)
        return 3;
    if (strcmp(name, "numeric_ge") == 0)
        return 4;
    return -1;
}

static int
flip_cmp(int cmp)
{
    switch (cmp)
    {
        case 1:
            return 3;
        case 2:
            return 4;
        case 3:
            return 1;
        case 4:
            return 2;
        default:
            return cmp;
    }
}

static bool
match_bits(Node *node, Var **varout, int32 *startout, int32 *lenout)
{
    FuncExpr *f;
    const char *name;
    Node *a0;
    Node *a1;
    Node *a2;
    Const *c1;
    Const *c2;

    if (!IsA(node, FuncExpr))
        return false;
    f = (FuncExpr *) node;
    if (list_length(f->args) != 3 || f->funcresulttype != NUMERICOID)
        return false;
    if (OidIsValid(genoid_nsp) && get_func_namespace(f->funcid) != genoid_nsp)
        return false;
    name = get_func_name(f->funcid);
    if (!name || (strcmp(name, "bits") != 0 && strcmp(name, "genoid_c_bits") != 0))
        return false;
    a0 = (Node *) linitial(f->args);
    a1 = (Node *) lsecond(f->args);
    a2 = (Node *) lthird(f->args);
    if (!IsA(a0, Var))
        return false;
    if (!IsA(a1, Const) || !IsA(a2, Const))
        return false;
    c1 = (Const *) a1;
    c2 = (Const *) a2;
    if (c1->consttype != INT4OID || c2->consttype != INT4OID ||
        c1->constisnull || c2->constisnull)
        return false;
    *varout = (Var *) a0;
    *startout = DatumGetInt32(c1->constvalue);
    *lenout = DatumGetInt32(c2->constvalue);
    return true;
}

static Node *
try_rewrite_bits(OpExpr *op)
{
    Oid funcid = op->opfuncid;
    int cmp;

    if (!OidIsValid(funcid))
        funcid = get_opcode(op->opno);
    cmp = numeric_cmp_code(funcid);
    Node *left;
    Node *right;
    Var *var = NULL;
    int32 start = 0;
    int32 len = 0;
    Const *kc = NULL;
    int64 v;
    uint64 lo64;
    uint64 hi64 = 0;
    bool has_hi;

    if (cmp < 0 || list_length(op->args) != 2)
        return NULL;
    left = (Node *) linitial(op->args);
    right = (Node *) lsecond(op->args);
    if (match_bits(left, &var, &start, &len) && IsA(right, Const))
        kc = (Const *) right;
    else if (match_bits(right, &var, &start, &len) && IsA(left, Const))
    {
        kc = (Const *) left;
        cmp = flip_cmp(cmp);
    }
    else
        return NULL;
    if (start != 0 || len < 1 || len > 63)
        return NULL;
    if (kc->consttype != NUMERICOID || kc->constisnull)
        return NULL;
    v = DatumGetInt64(DirectFunctionCall1(numeric_int8, kc->constvalue));
    if (v < 0)
        return NULL;
    lo64 = ((uint64) v) << (64 - len);
    has_hi = ((uint64) v + 1) != (1ULL << len);
    if (has_hi)
        hi64 = ((uint64) v + 1) << (64 - len);

    switch (cmp)
    {
        case 0: /* bits = V */
            if (has_hi)
                return and_nodes((Node *) make_uuid_op(uuid_ge_op, proc_uuid_ge,
                                                       copy_var_uuid(var),
                                                       make_uuid_const(lo64, 0)),
                                 (Node *) make_uuid_op(uuid_lt_op, proc_uuid_lt,
                                                       copy_var_uuid(var),
                                                       make_uuid_const(hi64, 0)));
            return (Node *) make_uuid_op(uuid_ge_op, proc_uuid_ge,
                                         copy_var_uuid(var),
                                         make_uuid_const(lo64, 0));
        case 4: /* bits >= V */
            return (Node *) make_uuid_op(uuid_ge_op, proc_uuid_ge,
                                         copy_var_uuid(var),
                                         make_uuid_const(lo64, 0));
        case 3: /* bits > V */
            if (!has_hi)
                return NULL;
            return (Node *) make_uuid_op(uuid_ge_op, proc_uuid_ge,
                                         copy_var_uuid(var),
                                         make_uuid_const(hi64, 0));
        case 2: /* bits <= V */
            if (!has_hi)
                return NULL;
            return (Node *) make_uuid_op(uuid_lt_op, proc_uuid_lt,
                                         copy_var_uuid(var),
                                         make_uuid_const(hi64, 0));
        case 1: /* bits < V */
            return (Node *) make_uuid_op(uuid_lt_op, proc_uuid_lt,
                                         copy_var_uuid(var),
                                         make_uuid_const(lo64, 0));
        default:
            return NULL;
    }
}

static Node *
genoid_mutator(Node *node, void *context)
{
    if (node == NULL)
        return NULL;
    if (IsA(node, OpExpr))
    {
        Node *rewritten = try_rewrite_bits((OpExpr *) node);

        if (rewritten)
            return rewritten;
    }
    return expression_tree_mutator(node, genoid_mutator, context);
}

/* expression_tree_mutator does not callback the root node, so try it first */
static Node *
mutate_root(Node *node)
{
    if (IsA(node, OpExpr))
    {
        Node *rewritten = try_rewrite_bits((OpExpr *) node);

        if (rewritten)
            return rewritten;
    }
    return expression_tree_mutator(node, genoid_mutator, NULL);
}

static void
genoid_rewrite_query(Query *parse)
{
    if (genoid_planner_rewrite && parse->jointree != NULL)
    {
        resolve_oids();
        if (OidIsValid(uuid_ge_op) && OidIsValid(uuid_lt_op))
        {
            if (parse->jointree->quals != NULL)
                parse->jointree->quals =
                    mutate_root(parse->jointree->quals);
            if (parse->havingQual != NULL)
                parse->havingQual = mutate_root(parse->havingQual);
        }
    }
}

#if PG_VERSION_NUM >= 180000
static PlannedStmt *
genoid_planner(Query *parse, const char *query_string, int cursorOptions,
               ParamListInfo boundParams)
{
    genoid_rewrite_query(parse);
    if (prev_planner_hook)
        return prev_planner_hook(parse, query_string, cursorOptions, boundParams);
    return standard_planner(parse, query_string, cursorOptions, boundParams);
}
#else
static PlannedStmt *
genoid_planner(Query *parse, int cursorOptions, ParamListInfo boundParams)
{
    genoid_rewrite_query(parse);
    if (prev_planner_hook)
        return prev_planner_hook(parse, cursorOptions, boundParams);
    return standard_planner(parse, cursorOptions, boundParams);
}
#endif

void
_PG_init(void)
{
    prev_planner_hook = planner_hook;
    planner_hook = genoid_planner;
    DefineCustomBoolVariable("genoid.enable_planner_rewrite",
                             "Rewrite genoid.bits prefix predicates to primary-key ranges.",
                             NULL, &genoid_planner_rewrite, true, PGC_USERSET, 0,
                             NULL, NULL, NULL);
}
