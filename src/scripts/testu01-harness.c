/* TestU01 stdin harness for GenoID local runs.
 * Buffers all of stdin into memory, then serves 32-bit words cyclically so
 * arbitrarily long batteries can run on a fixed-size sample file. Cyclic
 * reuse past the first pass is disclosed in the runner notes: p-values
 * after the wrap point are completeness, not independent draws.
 * Compile three binaries with -DSUITE_smallcrush, -DSUITE_crush, -DSUITE_bigcrush.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "TestU01.h"

static uint32_t *pool;
static size_t pool_len;
static size_t pool_pos;

static unsigned int stdin_bits(void)
{
   unsigned int v = (unsigned int) pool[pool_pos];
   pool_pos++;
   if (pool_pos >= pool_len)
      pool_pos = 0;
   return v;
}

int main(void)
{
   size_t cap = 1 << 20;
   size_t n = 0;
   pool = malloc(cap * sizeof *pool);
   if (!pool)
      return 1;
   for (;;) {
      if (n == cap) {
         cap *= 2;
         uint32_t *bigger = realloc(pool, cap * sizeof *pool);
         if (!bigger)
            return 1;
         pool = bigger;
      }
      if (fread(&pool[n], 1, 4, stdin) != 4)
         break;
      n++;
   }
   if (n == 0)
      return 1;
   pool_len = n;
   pool_pos = 0;
   {
   unif01_Gen *gen = unif01_CreateExternGenBits("stdin", stdin_bits);
#if defined(SUITE_crush)
   bbattery_Crush(gen);
#elif defined(SUITE_bigcrush)
   bbattery_BigCrush(gen);
#else
   bbattery_SmallCrush(gen);
#endif
   unif01_DeleteExternGenBits(gen);
   }
   free(pool);
   return 0;
}
