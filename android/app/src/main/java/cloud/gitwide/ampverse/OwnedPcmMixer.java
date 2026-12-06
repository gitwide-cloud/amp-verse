package cloud.gitwide.ampverse;

import java.util.Arrays;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Owned 48 kHz stereo master. One render thread consumes SPSC voice rings; render never acquires a
 * UI/decoder/encoder monitor or invokes external code. Production enables queued-preview true-peak
 * protection; raw mode remains for explicit diagnostics. Final saturation is a last safety guard.
 */
final class OwnedPcmMixer {
  static final int RATE = 48000, CHANNELS = 2, MAX_VOICES = 24;
  static final int MAX_RENDER_FRAMES = 1920, DEFAULT_QUEUE_FRAMES = RATE / 2;
  private static final int MARKERS = 128;

  enum Owner {
    PLAYER,
    DJ
  }

  enum Source {
    PLAYER,
    DECK_A,
    DECK_B,
    SCRATCH_A,
    SCRATCH_B,
    SAMPLER,
    PRIVATE_CUE
  }

  private final Voice[] registered = new Voice[MAX_VOICES];
  private volatile Voice[] voices = registered.clone();
  private final float[] sum = new float[(MAX_RENDER_FRAMES + OwnedMasterLimiter.LOOKAHEAD) * CHANNELS];
  private final OwnedMasterLimiter limiter;
  private final Buffer[] renderedBuffers = new Buffer[MAX_VOICES];
  private final Voice[] previousVoices = new Voice[MAX_VOICES];
  private final Buffer[] previousBuffers = new Buffer[MAX_VOICES];
  private final long[] previousReads = new long[MAX_VOICES];
  private final boolean[] previousCovered = new boolean[MAX_VOICES];
  private int previousVoiceCount;
  private volatile long controlTailEnd;

  OwnedPcmMixer() { this(false); }
  OwnedPcmMixer(boolean limited) { limiter = limited ? new OwnedMasterLimiter() : null; }
  OwnedMasterLimiter.Snapshot limiterSnapshot() { return limiter == null ? null : limiter.snapshot(); }
  long limitedFrames() { return limiter == null ? 0 : limiter.limitedFrames(); }
  long heavilyLimitedFrames() { return limiter == null ? 0 : limiter.heavilyLimitedFrames(); }
  float maximumReductionDb() { return limiter == null ? 0 : limiter.maximumReductionDb(); }
  private volatile Owner owner = Owner.PLAYER;
  private volatile MasterPcmQueue fanout, observedFanout;
  private volatile long frame, clippedSamples;
  private volatile float masterGain = 1f;

  Voice voice(Source source) {
    return voice(source, DEFAULT_QUEUE_FRAMES);
  }

  /** Registration runs on a control thread, never the render callback. */
  synchronized Voice voice(Source source, int capacity) {
    if (source == null || source == Source.PRIVATE_CUE)
      throw new IllegalArgumentException("Private cue never enters master");
    if (capacity < 1 || capacity > RATE || limiter != null && capacity <= OwnedMasterLimiter.LOOKAHEAD)
      throw new IllegalArgumentException("PCM queue must fit the preview and stay within one second");
    for (int i = 0; i < registered.length; i++)
      if (registered[i] == null) {
        Voice result = new Voice(this, source, capacity);
        registered[i] = result;
        voices = registered.clone();
        return result;
      }
    throw new IllegalStateException("Master voice limit reached");
  }

  void owner(Owner next) {
    if (next == null) throw new IllegalArgumentException("Owner required");
    owner = next;
  }

  Owner owner() {
    return owner;
  }

  boolean hasOwnedPcm() {
    return hasOwnedPcm(frame);
  }

  /** Queued decoded frames or source frames still awaiting the actual output presentation clock. */
  boolean hasOwnedPcm(long presentedFrame) {
    if (controlTailEnd > presentedFrame) return true;
    Owner selected = owner;
    Voice[] snapshot = voices;
    boolean scratchA = active(snapshot, Source.SCRATCH_A, selected),
        scratchB = active(snapshot, Source.SCRATCH_B, selected);
    for (Voice voice : snapshot) {
      if (voice == null || voice.closed || !voice.active || !permitted(voice.source, selected))
        continue;
      if ((voice.source == Source.DECK_A && scratchA)
          || (voice.source == Source.DECK_B && scratchB)) continue;
      Buffer data = voice.buffer;
      long consumed = data.read;
      if ((data.write > consumed || (consumed > 0 && data.lastOutputFrame > presentedFrame))
          && voice.buffer == data) return true;
    }
    return false;
  }

  long frames() {
    return frame;
  }

  long clippedSamples() {
    return clippedSamples;
  }

  StreamLoudness preparedLoudness(Source source,String mediaId) {
    StreamLoudness found=null;
    for(Voice voice:voices)if(voice!=null&&!voice.closed&&voice.source==source) {
      StreamLoudness snapshot=voice.loudness;
      if(snapshot.mediaId.equals(mediaId)) {
        if(found!=null)return null;
        found=snapshot;
      }
    }
    return found;
  }

  StreamLoudness sourceLoudness(Source source) {
    if(source==Source.DECK_A&&active(voices,Source.SCRATCH_A,owner))return sourceLoudness(Source.SCRATCH_A);
    if(source==Source.DECK_B&&active(voices,Source.SCRATCH_B,owner))return sourceLoudness(Source.SCRATCH_B);
    StreamLoudness found = null;
    for (Voice voice : voices) if (voice != null && !voice.closed && voice.active && voice.source == source) {
      if (found != null) return null; // Ambiguous ownership must not invent a deck measurement.
      found = voice.loudness;
    }
    return found;
  }

  void masterGain(float value) {
    if (!Float.isFinite(value) || value < 0 || value > 1)
      throw new IllegalArgumentException("Master gain must be zero to one");
    masterGain = value;
  }

  void fanout(MasterPcmQueue next) {
    observedFanout = next;
    fanout = next;
  }

  void detachFanout(MasterPcmQueue owned) {
    if (fanout == owned) fanout = null;
    owned.close();
  }

  long rejectedFanoutFrames() {
    MasterPcmQueue queue = observedFanout;
    return queue == null ? 0 : queue.rejectedFrames();
  }

  private synchronized void remove(Voice voice) {
    voice.closed = true;
    voice.active = false;
    for (int i = 0; i < registered.length; i++)
      if (registered[i] == voice) {
        registered[i] = null;
        voices = registered.clone();
        return;
      }
  }

  /** Bounded copies/arithmetic only. Exactly one caller owns the render clock. */
  void render(short[] output, int frames) {
    if (frames < 0 || frames > MAX_RENDER_FRAMES || output.length < frames * CHANNELS)
      throw new IllegalArgumentException("Invalid master block");
    if (frames == 0) return;
    int ahead = limiter == null ? 0 : OwnedMasterLimiter.LOOKAHEAD;
    Arrays.fill(sum, 0, (frames + ahead) * CHANNELS, 0f);
    Voice[] snapshot = voices;
    Arrays.fill(renderedBuffers, null);
    int renderedCount = 0;
    int continuityCount = 0;
    boolean continuousSources = true;
    Owner selected = owner;
    long start = frame;
    boolean scratchA = active(snapshot, Source.SCRATCH_A, selected),
        scratchB = active(snapshot, Source.SCRATCH_B, selected);
    for (Voice voice : snapshot) {
      if (voice == null || voice.closed || !voice.active || !permitted(voice.source, selected))
        continue;
      if ((voice.source == Source.DECK_A && scratchA)
          || (voice.source == Source.DECK_B && scratchB)) continue;
      Buffer b = voice.buffer;
      long read = b.read, write = b.write;
      long available = write - read;
      int count = (int)Math.min(frames, b.ended ? available : Math.max(0, available - ahead));
      // A retained, immutable source preview remains valid across fader/master gain
      // changes. It is invalid on transport/owner/voice changes or unfilled previews.
      int slot = continuityCount++;
      if (slot >= previousVoiceCount || previousVoices[slot] != voice
          || previousBuffers[slot] != b || previousReads[slot] != read
          || !previousCovered[slot]
          || count < frames && !(b.ended && available == 0)) continuousSources = false;
      previousVoices[slot] = voice;
      previousBuffers[slot] = b;
      previousReads[slot] = read + count;
      previousCovered[slot] = b.ended || count == frames && available - count >= ahead;
      float gain = voice.gain;
      long mediaStart = b.consumed;
      for (int i = 0; i < count; i++) {
        int at = (int) ((read + i) % b.capacity) * 2;
        sum[i * 2] += b.pcm[at] * gain;
        sum[i * 2 + 1] += b.pcm[at + 1] * gain;
      }
      // The retained queue supplies the limiter's future window without
      // consuming it or adding arbitrary offsets to the presentation clock.
      for (int i = 0; i < ahead && count + i < available; i++) {
        int at = (int)((read + count + i) % b.capacity) * 2;
        sum[(frames + i) * 2] += b.pcm[at] * gain;
        sum[(frames + i) * 2 + 1] += b.pcm[at + 1] * gain;
      }
      b.consumed += count;
      if (count > 0) { b.marker(start, mediaStart, count); renderedBuffers[renderedCount++] = b; }
      b.read = read + count;
    }
    float gain = masterGain;
    long clipped = clippedSamples;
    if (limiter != null) {
      for (int i = 0; i < (frames + ahead) * 2; i++) {
        float value = sum[i] * gain / 32768f;
        sum[i] = Float.isFinite(value) ? value : 0;
      }
      continuousSources &= continuityCount == previousVoiceCount;
      limiter.render(sum, output, frames, continuousSources);
      int tail = limiter.controlTailThrough();
      if (tail > 0) {
        controlTailEnd = Math.max(controlTailEnd, start + tail);
        for (int i = 0; i < renderedCount; i++) {
          Buffer b = renderedBuffers[i];
          b.lastOutputFrame = Math.max(b.lastOutputFrame, start + tail);
        }
      }
    } else for (int i = 0; i < frames * 2; i++) {
      float value = sum[i] * gain;
      if (value > Short.MAX_VALUE || value < Short.MIN_VALUE) clipped++;
      output[i] = (short) Math.max(Short.MIN_VALUE, Math.min(Short.MAX_VALUE, Math.round(value)));
    }
    for (int i = continuityCount; i < previousVoiceCount; i++) {
      previousVoices[i] = null;
      previousBuffers[i] = null;
    }
    previousVoiceCount = continuityCount;
    clippedSamples = clipped;
    MasterPcmQueue queue = fanout;
    if (queue != null && frames > 0 && !queue.offer(output, frames, start)) {
      queue.reject(frames);
      if (fanout == queue) fanout = null;
    }
    frame = start + frames;
  }

  private static boolean active(Voice[] voices, Source source, Owner owner) {
    if (owner != Owner.DJ) return false;
    for (Voice v : voices)
      if (v != null && !v.closed && v.source == source && v.active) return true;
    return false;
  }

  private static boolean permitted(Source source, Owner owner) {
    return owner == Owner.PLAYER ? source == Source.PLAYER : source != Source.PLAYER;
  }

  static final class Voice {
    private final OwnedPcmMixer mixer;
    final Source source;
    private final int capacity;
    private final AtomicLong epoch = new AtomicLong(1);
    private volatile Buffer buffer;
    private volatile float gain = 1;
    private volatile StreamLoudness loudness = new StreamLoudness("unbound", null);
    void loudness(StreamLoudness snapshot) { loudness = snapshot; }
    private volatile boolean active, closed;

    private Voice(OwnedPcmMixer mixer, Source source, int capacity) {
      this.mixer = mixer;
      this.source = source;
      this.capacity = capacity;
      buffer = new Buffer(capacity, 1, mixer.frame);
    }

    long generation() {
      return buffer.generation;
    }

    int queuedFrames() {
      Buffer b = buffer;
      long read = b.read;
      return (int) Math.max(0, Math.min(capacity, b.write - read));
    }

    int writableFrames() {
      return closed ? 0 : capacity - queuedFrames();
    }

    void gain(float value) {
      if (!Float.isFinite(value) || value < 0 || value > 2)
        throw new IllegalArgumentException("Voice gain must be zero to two");
      gain = value;
    }

    void play() {
      if (!closed) active = true;
    }

    void pause() {
      active = false;
    }

    void end() {
      buffer.ended = true;
    }

    /** One producer per voice; partial writes provide decoder backpressure. */
    int write(short[] input, int offsetFrames, int frames, long generation) {
      if (offsetFrames < 0 || frames < 0 || ((long) offsetFrames + frames) * 2 > input.length)
        throw new IllegalArgumentException("Invalid PCM range");
      Buffer b = buffer;
      if (closed || generation != b.generation || b.ended) return 0;
      long write = b.write, read = b.read;
      int accepted = (int) Math.min(frames, capacity - (write - read));
      for (int i = 0; i < accepted; i++) {
        int at = (int) ((write + i) % capacity) * 2;
        b.pcm[at] = input[(offsetFrames + i) * 2];
        b.pcm[at + 1] = input[(offsetFrames + i) * 2 + 1];
      }
      if (closed || buffer != b) return 0;
      b.write = write + accepted;
      return accepted;
    }

    /** Normalized floating PCM retains headroom until the common master output. */
    int writeFloat(float[] input, int offsetFrames, int frames, long generation) {
      if (offsetFrames < 0 || frames < 0 || ((long) offsetFrames + frames) * 2 > input.length)
        throw new IllegalArgumentException("Invalid PCM range");
      Buffer b = buffer;
      if (closed || generation != b.generation || b.ended) return 0;
      long write = b.write, read = b.read;
      int accepted = (int) Math.min(frames, capacity - (write - read));
      for (int i = 0; i < accepted; i++) {
        int at = (int) ((write + i) % capacity) * 2;
        float left = input[(offsetFrames + i) * 2], right = input[(offsetFrames + i) * 2 + 1];
        b.pcm[at] = sampleUnits(left);
        b.pcm[at + 1] = sampleUnits(right);
      }
      if (closed || buffer != b) return 0;
      b.write = write + accepted;
      return accepted;
    }

    private static float sampleUnits(float normalized) {
      float scaled = normalized * 32768f;
      return Float.isFinite(scaled) ? scaled : 0;
    }

    /** Control/decoder operation: a retired decoder cannot publish into the new ring. */
    synchronized long flush() {
      long next = epoch.incrementAndGet();
      if (next < 0) throw new IllegalStateException("PCM generation exhausted");
      buffer = new Buffer(capacity, next, mixer.frame);
      return next;
    }

    void close() {
      mixer.remove(this);
    }

    /** -1 means no stable position snapshot is retained; never invent a seek to zero. */
    long positionFrames(long presentedFrame) {
      Buffer b = buffer;
      long version = b.version.get();
      if ((version & 1) != 0) return -1;
      int count = b.markerCount, next = b.markerNext, oldest = (next - count + MARKERS) % MARKERS;
      if (count > 0 && b.mediaStart[oldest] > 0 && presentedFrame < b.outputStart[oldest])
        return -1;
      long position = 0;
      for (int i = 0; i < count; i++) {
        int at = (oldest + i) % MARKERS;
        if (presentedFrame < b.outputStart[at]) break;
        int elapsed = (int) Math.min(b.markerFrames[at], presentedFrame - b.outputStart[at]);
        position = b.mediaStart[at] + elapsed;
        if (elapsed < b.markerFrames[at]) break;
      }
      return buffer == b && b.version.get() == version ? position : -1;
    }

    boolean pending(long presentedFrame) {
      Buffer b = buffer;
      return b.read != b.write || presentedFrame < b.lastOutputFrame;
    }

    boolean drained(long presentedFrame) {
      Buffer b = buffer;
      return b.ended && b.read == b.write && presentedFrame >= b.lastOutputFrame;
    }
  }

  private static final class Buffer {
    final int capacity;
    final long generation;
    final float[] pcm;
    volatile long read, write, lastOutputFrame;
    volatile boolean ended;
    long consumed;
    int markerCount, markerNext;
    final AtomicLong version = new AtomicLong();
    final long[] outputStart = new long[MARKERS], mediaStart = new long[MARKERS];
    final int[] markerFrames = new int[MARKERS];

    Buffer(int capacity, long generation, long frame) {
      this.capacity = capacity;
      this.generation = generation;
      lastOutputFrame = frame;
      pcm = new float[capacity * 2];
    }

    void marker(long output, long media, int count) {
      version.incrementAndGet();
      outputStart[markerNext] = output;
      mediaStart[markerNext] = media;
      markerFrames[markerNext] = count;
      markerNext = (markerNext + 1) % MARKERS;
      markerCount = Math.min(MARKERS, markerCount + 1);
      lastOutputFrame = output + count;
      version.incrementAndGet();
    }
  }
}
