package cloud.gitwide.ampverse;

/**
 * Stereo-linked, five-millisecond lookahead for a floating-point master before PCM16 conversion.
 * Matches amp-core's four-phase windowed-sinc detector and -1.5 dB ceiling. Construct/reset on the
 * owning render thread; process allocates nothing and performs no locking or I/O. The caller must
 * account for latency in media markers and render the delayed tail before reporting end-of-stream.
 * This detector is not a substitute for an independent oversampled output measurement.
 */
final class TruePeakLimiter {
  private static final float CEILING = .84139514f;
  private final float[][] history = new float[16][2], interpolation = new float[4][16];
  private final float[][] delay;
  private final long[] peakFrames;
  private final float[] peaks;
  private final float release;
  private int historyAt, head, count, delayAt;
  private long frame, limitedFrames, heavilyLimitedFrames;
  private float gain = 1, minimumGain = 1;
  private float left, right;

  TruePeakLimiter(int sampleRate) {
    if (sampleRate < 8000 || sampleRate > 192000)
      throw new IllegalArgumentException("Unsupported limiter rate");
    int length = sampleRate * 5 / 1000;
    delay = new float[length][2];
    peakFrames = new long[length + 2];
    peaks = new float[length + 2];
    release = (float) (1 - Math.exp(-1. / (sampleRate * .060)));
    for (int phase = 0; phase < 4; phase++) {
      float sum = 0;
      for (int k = 0; k < 16; k++) {
        double x = k - (7. + phase / 4.);
        double sinc = Math.abs(x) < 1e-12 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x);
        float value = (float) (sinc * (.5 + .5 * Math.cos(Math.PI * x / 8.)));
        interpolation[phase][k] = value;
        sum += value;
      }
      for (int k = 0; k < 16; k++) interpolation[phase][k] /= sum;
    }
  }

  int latencyFrames() { return delay.length; }
  float currentGain() { return gain; }
  float left() { return left; }
  float right() { return right; }
  long limitedFrames() { return limitedFrames; }
  long heavilyLimitedFrames() { return heavilyLimitedFrames; }
  float maximumReductionDb() { return (float) (-20 * Math.log10(minimumGain)); }

  void process(float inputLeft, float inputRight) {
    inputLeft = Float.isFinite(inputLeft) ? inputLeft : 0;
    inputRight = Float.isFinite(inputRight) ? inputRight : 0;
    float peak = Math.max(Math.abs(inputLeft), Math.abs(inputRight));
    history[historyAt][0] = inputLeft;
    history[historyAt][1] = inputRight;
    historyAt = (historyAt + 1) % 16;
    for (float[] coefficients : interpolation) {
      double l = 0, r = 0;
      for (int k = 0; k < 16; k++) {
        float[] sample = history[(historyAt + k) % 16];
        l += coefficients[k] * sample[0];
        r += coefficients[k] * sample[1];
      }
      peak = Math.max(peak, (float) Math.max(Math.abs(l), Math.abs(r)));
    }
    long oldest = Math.max(0, frame - delay.length);
    while (count > 0 && peakFrames[head] < oldest) {
      head = (head + 1) % peaks.length;
      count--;
    }
    while (count > 0 && peaks[(head + count - 1) % peaks.length] <= peak) count--;
    int at = (head + count) % peaks.length;
    peakFrames[at] = frame;
    peaks[at] = peak;
    count++;
    float target = Math.min(1, CEILING / Math.max(1e-20f, peaks[head]));
    gain = Math.min(gain + (1 - gain) * release, target);
    left = delay[delayAt][0] * gain;
    right = delay[delayAt][1] * gain;
    if (delay[delayAt][0] != 0 || delay[delayAt][1] != 0) {
      // Measure attenuation of real delayed audio, not startup/underflow silence.
      minimumGain = Math.min(minimumGain, gain);
      if (gain < .999f) limitedFrames++;
      if (gain < .5011872f) heavilyLimitedFrames++; // More than 6 dB attenuation.
    }
    delay[delayAt][0] = inputLeft;
    delay[delayAt][1] = inputRight;
    delayAt = (delayAt + 1) % delay.length;
    frame++;
  }

  /** Discard a retired bus's audio and detector history; never retain it across owner changes. */
  void reset() {
    for (float[] sample : history) java.util.Arrays.fill(sample, 0);
    for (float[] sample : delay) java.util.Arrays.fill(sample, 0);
    java.util.Arrays.fill(peaks, 0);
    java.util.Arrays.fill(peakFrames, 0);
    historyAt = head = count = delayAt = 0;
    frame = limitedFrames = heavilyLimitedFrames = 0;
    gain = minimumGain = 1;
    left = right = 0;
  }
}
