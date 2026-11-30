#include <stdbool.h>
#include <stdint.h>

typedef struct Saver Saver;

Saver *mazie_new(void *layer, uint32_t width, uint32_t height, uint32_t cell, uint64_t seed);
bool mazie_frame(Saver *saver, double seconds);
void mazie_free(Saver *saver);
