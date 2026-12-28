#include <stdbool.h>
#include <stdint.h>

typedef struct Saver Saver;

// `screen` says which it is for, and `copy` which this is of the copies in this process.
// Older ones, with lower numbers, leave the hedge mazes to the newest.
Saver *mazie_new(void *layer, uint32_t width, uint32_t height, float scale, uint64_t seed,
                 const char *settings, uint32_t screen, uint32_t copy);
bool mazie_frame(Saver *saver, double seconds);
// The next line about how well it is keeping up, or NULL. It lasts until the next call.
const char *mazie_report(Saver *saver);
// Settings are a line of text: see crates/mazie-render/src/settings.rs. This gives them
// in full, with the default for any part left out; "" gives the defaults.
const char *mazie_settings(const char *text);
// What is wrong with them, in words for the user, or NULL. The text from either lasts
// until the next call to one of them.
const char *mazie_settings_fault(const char *text);
void mazie_free(Saver *saver);
