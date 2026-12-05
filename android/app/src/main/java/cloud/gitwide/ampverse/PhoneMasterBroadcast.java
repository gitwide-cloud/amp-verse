package cloud.gitwide.ampverse;

import java.io.IOException;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

/** One service-owned sender; encoding/networking never run on the master render thread. */
final class PhoneMasterBroadcast implements AutoCloseable {
  interface PacketSink {
    void packet(byte[] mp3, int count) throws IOException;
  }

  interface Encoder extends AutoCloseable {
    default void prepare() throws IOException {}

    void encode(MasterPcmQueue source, AtomicBoolean cancelled, PacketSink sink) throws IOException;

    void cancel();

    @Override
    void close();
  }

  interface Encoders {
    Encoder create() throws IOException;
  }

  private final OwnedPcmMixer mixer;
  private final Encoders encoders;
  private final Consumer<String> events;
  private final Consumer<Boolean> availability;
  private volatile boolean onAir;
  private volatile Job current;
  private volatile String status = "Phone broadcast stopped";
  private volatile Throwable failure;
  Throwable failure(){return failure;}
  private boolean closed;

  PhoneMasterBroadcast(OwnedPcmMixer mixer, Encoders encoders, Consumer<String> events) {
    this(mixer,encoders,events,active->{});
  }
  PhoneMasterBroadcast(OwnedPcmMixer mixer,Encoders encoders,Consumer<String> events,Consumer<Boolean> availability){
    this.mixer=mixer;this.encoders=encoders;this.events=events;this.availability=availability;
  }

  synchronized void start(PhoneLiveSession session, BooleanSupplier stillSelected)
      throws IOException {
    start(session, stillSelected, stillSelected);
  }

  synchronized void start(
      PhoneLiveSession session, BooleanSupplier stillSelected, BooleanSupplier eligible)
      throws IOException {
    if (closed || current != null)
      throw new IOException("Stop the current phone broadcast before choosing another source");
    if (!stillSelected.getAsBoolean())
      throw new IOException("Playback or host selection changed; choose the source again");
    failure=null;
    Job job = new Job(session, stillSelected, eligible);
    current = job;
    update("Preparing this phone’s master broadcast");
    Thread worker = new Thread(() -> run(job), "amp-phone-broadcast");
    worker.setDaemon(true);
    worker.start();
  }

  boolean active() {
    return current != null;
  }

  String status() {
    return status;
  }

  private synchronized void onAir(boolean active){if(onAir!=active){onAir=active;availability.accept(active);}}

  synchronized void stop() {
    Job job = current;
    if (job != null && job.cancelled.compareAndSet(false, true)) {
      job.session.cancel();job.encodingCancelled.set(true);
      Encoder encoder = job.encoder;
      if (encoder != null) encoder.cancel();
    }
    onAir(false);
  }

  private void update(String text) {
    if (text.equals(status)) return;
    status = text;
    try {
      events.accept(text);
    } catch (RuntimeException ignored) {
    }
  }

  private void run(Job job) {
    try {
      for (int attempt = 0; !job.cancelled.get(); attempt++) {
        job.encodingCancelled.set(false);
        MasterPcmQueue queue = new MasterPcmQueue(OwnedPcmMixer.RATE / 4);
        Encoder encoder = null;
        try {
          encoder = encoders.create();
          job.encoder = encoder;
          // Native pipe/codec startup may take seconds; export only current audio once ready.
          encoder.prepare();
          if (job.cancelled.get()) break;
          // A guarded reconnect is control traffic, not part of the live PCM deadline.
          // Keep rendering locally and attach fresh capture only after the owner is ready.
          if (job.session.state() == PhoneLiveSession.State.RECONNECTING) {
            if (!job.eligible.getAsBoolean())
              throw new PhoneLiveSession.Rejected("Source changed during reconnect");
            job.session.resume();
          }
          if (job.cancelled.get()) break;
          // Attaching capture is earlier than the encoder consumer's first read.
          // Keep startup audio out of the live budget until that consumer runs;
          // its first read acknowledges the gate and capture starts from now.
          queue.suspendCapture();
          queue.resumeCapture();
          mixer.fanout(queue);
          Encoder activeEncoder=encoder;
          try(PhoneMasterUpload uploads=new PhoneMasterUpload(job.session,queue,job.encodingCancelled,
              job.selected,job.eligible,activeEncoder::cancel,()->{
                synchronized(PhoneMasterBroadcast.this){if(current==job&&!job.cancelled.get())onAir(true);}
                update("This phone's master is broadcasting");
              })){
            try{encoder.encode(queue,job.encodingCancelled,uploads::packet);}
            catch(IOException error){IOException uploadError=uploads.failure();if(uploadError!=null)throw uploadError;throw error;}
            IOException uploadError=uploads.failure();if(uploadError!=null)throw uploadError;
            if(!job.cancelled.get())throw new IOException("Phone encoder stopped unexpectedly");
          }
          break;
        } catch (IOException error) {
          onAir(false);
          if (job.cancelled.get()) break;
          if (error instanceof PhoneLiveSession.Rejected
              || attempt >= 2
              || job.session.state() == PhoneLiveSession.State.IDLE
              || job.session.state() == PhoneLiveSession.State.FAILED) throw error;
          if (job.session.state() == PhoneLiveSession.State.LIVE) job.session.restartEncoder();
          update("Reconnecting phone broadcast from current audio");
        } finally {
          mixer.detachFanout(queue);
          job.encoder = null;
          if (encoder != null) encoder.close();
        }
        try {
          Thread.sleep(250L * (attempt + 1));
        } catch (InterruptedException error) {
          Thread.currentThread().interrupt();
          break;
        }
      }
    } catch (IOException | RuntimeException error) {
      if (!job.cancelled.get()){
        failure=error;
        update("Phone broadcast stopped. Playback continues locally; reconnect explicitly.");
      }
    } finally {
      onAir(false);
      job.session.finish();
      if (job.cancelled.get()) update("Phone broadcast stopped");
      synchronized (this) {
        if (current == job) current = null;
      }
    }
  }

  @Override
  public synchronized void close() {
    closed = true;
    stop();
  }

  private static final class Job {
    final PhoneLiveSession session;
    final BooleanSupplier selected, eligible;
    final AtomicBoolean cancelled = new AtomicBoolean();
    final AtomicBoolean encodingCancelled = new AtomicBoolean();
    volatile Encoder encoder;

    Job(PhoneLiveSession session, BooleanSupplier selected, BooleanSupplier eligible) {
      this.session = session;
      this.selected = selected;
      this.eligible = eligible;
    }
  }
}
