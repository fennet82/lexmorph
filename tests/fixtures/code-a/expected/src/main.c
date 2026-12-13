#include <bla/core.h>
#include "hello.h"
int hello_total(struct HelloState *s, int hello_step) { return s->hello_count + hello_step; }
