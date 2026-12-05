PG_CONFIG ?= pg_config

MODULES = genoid_native
UNAME_S := $(shell uname -s 2>/dev/null)
ifeq ($(UNAME_S),Windows_NT)
PG_CPPFLAGS = -Iwin32-shim
endif

PGXS := $(shell $(PG_CONFIG) --pgxs)
include $(PGXS)
