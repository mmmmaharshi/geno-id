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
