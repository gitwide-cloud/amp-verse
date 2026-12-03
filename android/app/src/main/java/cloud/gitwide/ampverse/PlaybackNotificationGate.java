package cloud.gitwide.ampverse;

/** Main-thread, trailing latest-state publication. Idle instances schedule no work. */
final class PlaybackNotificationGate implements AutoCloseable {
  interface Scheduler {
    long now();
    void post(Runnable task,long delayMs);
    void remove(Runnable task);
  }
  // Stay below Android's per-package notification enqueue quota, including
  // duplicate Media3 state events during rapid Player/deck handoffs.
  static final long INTERVAL_MS=350;
  private final Scheduler scheduler;
  private final Runnable publish;
  private final Runnable flush=this::flush;
  private long next;
  private boolean pending,closed;

  PlaybackNotificationGate(Scheduler scheduler,Runnable publish){
    this.scheduler=scheduler;this.publish=publish;
  }

  void request(){
    if(closed||pending)return;
    pending=true;
    scheduler.post(flush,Math.max(0,next-scheduler.now()));
  }

  private void flush(){
    if(closed)return;
    pending=false;
    next=scheduler.now()+INTERVAL_MS;
    // Resolve the selected source at publication, never replay an old snapshot.
    publish.run();
  }

  @Override public void close(){
    closed=true;
    if(pending)scheduler.remove(flush);
    pending=false;
  }
}
