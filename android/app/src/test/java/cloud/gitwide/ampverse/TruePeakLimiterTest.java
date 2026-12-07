package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;

public final class TruePeakLimiterTest {
  @Test public void quietInputRetainsEveryFrameAndExactTail() {
    TruePeakLimiter limiter = new TruePeakLimiter(48000);
    assertEquals(240, limiter.latencyFrames());
    for (int i = 0; i < 1000 + 240; i++) {
      limiter.process(i < 1000 ? i / 10000f : 0, i < 1000 ? -i / 20000f : 0);
      int source = i - 240;
      assertEquals(source >= 0 && source < 1000 ? source / 10000f : 0, limiter.left(), 1e-7f);
      assertEquals(limiter.left() * -.5f, limiter.right(), 1e-7f);
    }
    assertEquals(0, limiter.limitedFrames());
    assertEquals(0, limiter.maximumReductionDb(), 0);
  }

  @Test public void hotSignalRemainsLinkedAndReportsHeavyLimiting() {
    TruePeakLimiter limiter = new TruePeakLimiter(48000);
    for (int i = 0; i < 48000; i++) {
      float value = 4 * (float) Math.sin(i * .12);
      limiter.process(value, value * .5f);
      assertTrue(Math.abs(limiter.left()) <= .8414f);
      assertEquals(limiter.left() * .5f, limiter.right(), 1e-7f);
    }
    assertTrue(limiter.heavilyLimitedFrames() > 40000);
    assertTrue(limiter.maximumReductionDb() > 12);
  }

  @Test public void resetDropsOldOwnerAudioAndAllMeasurements() {
    TruePeakLimiter limiter = new TruePeakLimiter(44100);
    for (int i = 0; i < 1000; i++) limiter.process(4, 4);
    limiter.reset();
    for (int i = 0; i < limiter.latencyFrames() * 2; i++) {
      limiter.process(0, 0);
      assertEquals(0, limiter.left(), 0);
      assertEquals(0, limiter.right(), 0);
    }
    assertEquals(0, limiter.limitedFrames());
    assertEquals(0, limiter.maximumReductionDb(), 0);
  }

  @Test public void telemetryDoesNotCountLookaheadOrSilentReleaseAsAudibleLimiting() {
    TruePeakLimiter limiter = new TruePeakLimiter(48000);
    limiter.process(4, 2);
    assertEquals(0, limiter.limitedFrames());
    assertEquals(0, limiter.maximumReductionDb(), 0);
    for (int i = 0; i < limiter.latencyFrames(); i++) limiter.process(0, 0);
    assertEquals(1, limiter.limitedFrames());
    assertEquals(1, limiter.heavilyLimitedFrames());
    assertTrue(limiter.maximumReductionDb() > 12);
    for (int i = 0; i < 48000; i++) limiter.process(0, 0);
    assertEquals(1, limiter.limitedFrames());
    assertEquals(1, limiter.heavilyLimitedFrames());
  }

  @Test public void nonFiniteInputCannotPoisonFutureOutput() {
    TruePeakLimiter limiter = new TruePeakLimiter(48000);
    limiter.process(Float.NaN, Float.POSITIVE_INFINITY);
    for (int i = 0; i < 1000; i++) {
      limiter.process(.1f, -.1f);
      assertTrue(Float.isFinite(limiter.left()));
      assertTrue(Float.isFinite(limiter.right()));
    }
  }

  @Test public void independentSixteenTimesMeterChecksReconstructedOutput() {
    TruePeakLimiter limiter = new TruePeakLimiter(48000);
    float[] rendered = new float[4096];
    for (int i = 0; i < rendered.length; i++) {
      float input = (float) (1.3 * Math.sin(2 * Math.PI * .23 * i + .71)
          + .6 * Math.sin(2 * Math.PI * .41 * i));
      limiter.process(input, -input);
      rendered[i] = limiter.left();
      assertEquals(-limiter.left(), limiter.right(), 1e-7f);
    }
    // Independent 64-tap Blackman-windowed reconstruction, not the limiter's
    // 16-tap raised-cosine detector. Ignore the truncated fixture's last edge.
    double peak = 0;
    for (int center = 32; center < rendered.length - 32; center++) {
      for (int phase = 0; phase < 16; phase++) {
        double value = 0, norm = 0;
        for (int k = -31; k <= 32; k++) {
          double x = k - phase / 16.;
          double sinc = Math.abs(x) < 1e-12 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x);
          double coefficient = sinc * (.42 + .5 * Math.cos(Math.PI * x / 32.)
              + .08 * Math.cos(2 * Math.PI * x / 32.));
          value += coefficient * rendered[center + k];
          norm += coefficient;
        }
        peak = Math.max(peak, Math.abs(value / norm));
      }
    }
    assertTrue("Reconstructed output must stay below -1 dBTP; peak=" + peak,
        peak <= Math.pow(10, -1. / 20));
  }
}
