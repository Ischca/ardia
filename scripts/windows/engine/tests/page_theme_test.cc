#include "ardia/win/page_theme.h"

#include <cassert>
#include <iostream>
#include <string>

namespace {

using namespace ardia_win::page_theme;

void TestAPageWithoutAThemeColorTakesItsSampledHeader() {
  const std::optional<Sample> shown =
      Shown(std::nullopt, Sample{"#1A2B3C", "header"});
  assert(shown && *shown == (Sample{"#1A2B3C", "header"}));
}

void TestTheSampleOverridesALightMetaTheScriptRejected() {
  const std::optional<Sample> shown =
      Shown(0xffffffffu, Sample{"#121212", "background"});
  assert(shown && *shown == (Sample{"#121212", "background"}));
}

void TestAMetaColorStillShowsBeforeTheFirstSample() {
  const std::optional<Sample> shown = Shown(0xff12abefu, std::nullopt);
  assert(shown && *shown == (Sample{"#12abef", "meta"}));
}

void TestNothingToShowStaysClear() {
  assert(!Shown(std::nullopt, std::nullopt));
}

void TestOnlyHexColorsFromKnownSourcesAreRead() {
  const std::string hex = "#1a2B3c";
  const std::string header = "header";
  assert(Read(&hex, &header) == (Sample{"#1a2B3c", "header"}));
  for (const std::string bad :
       {"red", "#12345", "#1234567", "#12345g", "1a2b3c4", ""}) {
    assert(!Read(&bad, &header));
  }
  for (const std::string bad : {"page", "", "Meta"}) {
    assert(!Read(&hex, &bad));
  }
  assert(!Read(nullptr, &header));
  assert(!Read(&hex, nullptr));
}

void TestMetaHexDropsAlpha() {
  assert(MetaHex(0x80010203u) == "#010203");
  assert(MetaHex(0xff000000u) == "#000000");
}

}

int main() {
  TestAPageWithoutAThemeColorTakesItsSampledHeader();
  TestTheSampleOverridesALightMetaTheScriptRejected();
  TestAMetaColorStillShowsBeforeTheFirstSample();
  TestNothingToShowStaysClear();
  TestOnlyHexColorsFromKnownSourcesAreRead();
  TestMetaHexDropsAlpha();
  std::cout << "page_theme_test passed\n";
  return 0;
}
