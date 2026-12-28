/* Hand-off between apps (include/handoff.h, docs/handoff.md) */
#include "c3os.h"
#include "c3sys.h"
#include "handoff.h"

int handoff_send(const struct c3_handoff *h) { return (int)SC1(C3_handoff, h); }
int handoff_take(struct c3_handoff_item *out, void *data, uint32_t max) { return (int)SC3(C3_handoff_take, out, data, max); }
