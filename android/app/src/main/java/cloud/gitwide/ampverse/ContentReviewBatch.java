package cloud.gitwide.ampverse;

import java.util.concurrent.atomic.AtomicBoolean;

/** One explicit content-review operation per song; cancellation stops after the current owner save. */
final class ContentReviewBatch implements Runnable {
  interface SaveSong { void save(int index) throws Exception; }
  interface Observer { void changed(Progress progress); }
  static final class Failure {
    final int index; final String reason;
    Failure(int index,String reason){this.index=index;this.reason=reason;}
  }
  static final class Progress {
    final int total, processed, saved, failed;
    final boolean finished, cancelled;
    final String firstError;
    final java.util.List<Failure> failures;
    Progress(int total,int processed,int saved,int failed,boolean finished,boolean cancelled,String firstError,java.util.List<Failure> failures) {
      this.total=total;this.processed=processed;this.saved=saved;this.failed=failed;
      this.finished=finished;this.cancelled=cancelled;this.firstError=firstError;
      this.failures=finished?java.util.Collections.unmodifiableList(new java.util.ArrayList<>(failures)):java.util.Collections.emptyList();
    }
  }
  private final int total;
  private final SaveSong save;
  private final Observer observer;
  private final AtomicBoolean stop=new AtomicBoolean(), submitted=new AtomicBoolean(), started=new AtomicBoolean();
  ContentReviewBatch(int total,SaveSong save,Observer observer) {
    if(total<=0||save==null||observer==null)throw new IllegalArgumentException("Choose songs before marking content");
    this.total=total;this.save=save;this.observer=observer;
  }
  void start() {
    if(!submitted.compareAndSet(false,true))throw new IllegalStateException("Content marking was already submitted");
    try {ContentReviewProtocol.submit(this);}
    catch(java.util.concurrent.RejectedExecutionException busy){submitted.set(false);throw busy;}
  }
  void cancel(){stop.set(true);}
  @Override public void run() {
    if(!started.compareAndSet(false,true))throw new IllegalStateException("Content marking was already run");
    int processed=0,saved=0,failed=0;String firstError=null;
    java.util.List<Failure> failures=new java.util.ArrayList<>();
    try {
      for(int index=0;index<total&&!stop.get()&&!Thread.currentThread().isInterrupted();index++) {
        try {save.save(index);saved++;}
        catch(InterruptedException interrupted) {
          Thread.currentThread().interrupt();failed++;
          String reason="Content marking was interrupted";failures.add(new Failure(index,reason));
          if(firstError==null)firstError=reason;
        } catch(Exception error) {
          failed++;
          String reason=error.getMessage()==null?"Song could not be marked":error.getMessage();
          failures.add(new Failure(index,reason));if(firstError==null)firstError=reason;
        }
        processed++;
        observer.changed(new Progress(total,processed,saved,failed,false,false,firstError,failures));
      }
    } finally {
      observer.changed(new Progress(total,processed,saved,failed,true,
          processed<total&&(stop.get()||Thread.currentThread().isInterrupted()),firstError,failures));
    }
  }
}
