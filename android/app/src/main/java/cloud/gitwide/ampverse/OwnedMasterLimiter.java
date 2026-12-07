package cloud.gitwide.ampverse;

/** Bounded preview of queued master PCM; source clocks advance only for presented content. */
final class OwnedMasterLimiter {
  static final int LOOKAHEAD = 240;
  private final TruePeakLimiter limiter = new TruePeakLimiter(48000);
  private final float[] preview = new float[LOOKAHEAD * 2], history = new float[32];
  private boolean primed;
  private static final int DECLICK = 64;
  private int declickAt = DECLICK;
  private float lastLeft, lastRight, fromLeft, fromRight;
  private int controlTailThrough;
  int controlTailThrough() { return controlTailThrough; }
  private long limitedFrames, heavilyLimitedFrames;
  private float maximumReductionDb,minimumGain=1;

  static final class Snapshot {
    final long limited, heavy;
    final float maximumDb;
    Snapshot(long limited,long heavy,float maximumDb){this.limited=limited;this.heavy=heavy;this.maximumDb=maximumDb;}
  }
  private static final class Bank {
    final java.util.concurrent.atomic.AtomicLong version=new java.util.concurrent.atomic.AtomicLong();
    volatile long limited,heavy;
    volatile float maximumDb;
  }
  private final Bank first=new Bank(),second=new Bank();
  private volatile Bank published=first;
  Snapshot snapshot() {
    for(int attempt=0;attempt<8;attempt++){
      Bank bank=published;long version=bank.version.get();
      if((version&1)!=0)continue;
      long limited=bank.limited,heavy=bank.heavy;float maximum=bank.maximumDb;
      if(bank.version.get()==version)return new Snapshot(limited,heavy,maximum);
    }
    return null; // Explicit unavailable diagnostic, never a fabricated interval.
  }
  private void publish() {
    Bank next=published==first?second:first;
    next.version.incrementAndGet();
    next.limited=limitedFrames;next.heavy=heavilyLimitedFrames;next.maximumDb=maximumReductionDb;
    next.version.incrementAndGet();
    published=next;
  }

  long limitedFrames() { return published.limited; }
  long heavilyLimitedFrames() { return published.heavy; }
  float maximumReductionDb() { return published.maximumDb; }

  void render(float[] samples, short[] output, int frames, boolean continuousSources) {
    // Ordinary gain changes travel through the existing five-millisecond FIFO.
    // Never repair them by holding one old sample across a continuing waveform.
    boolean unchanged = primed && continuousSources;
    if (!unchanged) {
      unchanged = primed;
      for (int i = 0; i < LOOKAHEAD * 2 && unchanged; i++) unchanged = samples[i] == preview[i];
    }
    if (!unchanged) {
      if (primed) { declickAt = 0; fromLeft = lastLeft; fromRight = lastRight; }
      // Discard invalidated preview on seek/clear/pause/owner changes. Only the
      // detector history is seeded; retired audio is never copied to output.
      limiter.reset();
      for (int i = 0; i < history.length; i += 2) limiter.process(history[i], history[i + 1]);
      for (int i = 0; i < LOOKAHEAD; i++) limiter.process(samples[i * 2], samples[i * 2 + 1]);
    }
    controlTailThrough = Math.max(0, DECLICK - declickAt);
    for (int i = 0; i < frames; i++) {
      int ahead = (i + LOOKAHEAD) * 2;
      limiter.process(samples[ahead], samples[ahead + 1]);
      float left = limiter.left(), right = limiter.right();
      // A new control decision cannot alter audio already handed to hardware.
      // Bridge the resulting edge (1.33 ms) instead of emitting a peak-producing
      // phase discontinuity. No retired source samples are retained or replayed.
      if (declickAt < DECLICK) {
        double blend = .5 - .5 * Math.cos(Math.PI * (++declickAt) / DECLICK);
        left = (float)(fromLeft + blend * (left - fromLeft));
        right = (float)(fromRight + blend * (right - fromRight));
      }
      lastLeft = left; lastRight = right;
      output[i * 2] = quantize(left);
      output[i * 2 + 1] = quantize(right);
      // Count the delayed audio actually emitted, including a gain change's
      // retained tail; current input may already be muted or belong to silence.
      if (left != 0 || right != 0) {
        float gain = limiter.currentGain();
        if (gain < .999f) limitedFrames++;
        if (gain < .5011872f) heavilyLimitedFrames++;
        minimumGain = Math.min(minimumGain,gain);
      }
    }
    System.arraycopy(samples, frames * 2, preview, 0, preview.length);
    // Preserve preceding input for the interpolation detector at discontinuities.
    if (frames >= 16) System.arraycopy(samples, (frames - 16) * 2, history, 0, history.length);
    else {
      System.arraycopy(history, frames * 2, history, 0, history.length - frames * 2);
      System.arraycopy(samples, 0, history, history.length - frames * 2, frames * 2);
    }
    primed = true;
    maximumReductionDb=(float)(-20*Math.log10(minimumGain));
    publish();
  }

  private static short quantize(float value) {
    if (!Float.isFinite(value)) return 0;
    return (short)Math.max(Short.MIN_VALUE,Math.min(Short.MAX_VALUE,Math.round(value * 32768f)));
  }
}
