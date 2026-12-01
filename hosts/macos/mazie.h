#include <stdbool.h>
#include <stdint.h>

typedef struct Saver Saver;

Saver *mazie_new(void *layer, uint32_t width, uint32_t height, float scale, uint64_t seed);
bool mazie_frame(Saver *saver, double seconds);
// The next line about how well it is keeping up, or NULL. It lasts until the next call.
const char *mazie_report(Saver *saver);
void mazie_free(Saver *saver);
