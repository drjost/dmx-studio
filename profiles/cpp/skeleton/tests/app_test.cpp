// Smoke test until the first requirement exists. Real tests carry an at-req comment.
#include "app.hpp"

#include <gtest/gtest.h>

TEST(App, VersionIsSet) { EXPECT_FALSE(app::version().empty()); }
