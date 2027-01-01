/* C3_sbx_confine for programs (include/confine.h). */
#include "c3os.h"
#include "c3sys.h"
#include "confine.h"

int c3_confine(const struct c3_confine *c) { return (int)SC3(C3_sbx_confine, c, 0, 0); }
