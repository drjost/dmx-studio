package app;

import static org.junit.jupiter.api.Assertions.assertFalse;

import org.junit.jupiter.api.Test;

/** Smoke test until the first requirement exists. Real tests carry an at-req comment. */
class AppTest {
  @Test
  void versionIsSet() {
    assertFalse(App.VERSION.isEmpty());
  }

  @Test
  void mainRuns() {
    App.main(new String[0]);
  }
}
