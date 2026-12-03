package cloud.gitwide.ampverse;

/** Bounded SPSC post-master ring: render producer, encoder consumer, no monitors. */
final class MasterPcmQueue {
  enum Rejection { NONE, CLOSED, INVALID_RANGE, CAPACITY, DISCONTINUITY }
  private volatile Rejection lastRejection=Rejection.NONE;
  Rejection lastRejection(){return lastRejection;}
  private boolean rejectOffer(Rejection reason){lastRejection=reason;return false;}
  private final short[] pcm;
  private final int capacity;
  private volatile long read,write,rejected;
  private volatile boolean closed,captureSuspended,resumeRequested;
  private volatile long captureEpoch;
  private long producerEpoch,consumerEpoch;
  // Initial authorization is control traffic before this export is on air.
  // Producer/consumer each reset only their own cursor/continuity state.
  void suspendCapture(){resumeRequested=false;captureSuspended=true;captureEpoch++;}
  void resumeCapture(){resumeRequested=true;}
  boolean captureSuspended(){return captureSuspended;}
  long captureEpoch(){return captureEpoch;}
  private long nextMasterFrame=-1;
  MasterPcmQueue(int capacity){if(capacity<1||capacity>OwnedPcmMixer.RATE)throw new IllegalArgumentException("Export queue bounded to one second");this.capacity=capacity;pcm=new short[capacity*2];}
  boolean offer(short[] input,int frames,long masterFrame){
    if(closed)return rejectOffer(Rejection.CLOSED);
    if(frames<0||(long)frames*2>input.length)return rejectOffer(Rejection.INVALID_RANGE);
    if(captureSuspended)return true;
    long epoch=captureEpoch;if(producerEpoch!=epoch){nextMasterFrame=-1;producerEpoch=epoch;}
    long at=write,consumed=read;
    if(frames>capacity-(at-consumed))return rejectOffer(Rejection.CAPACITY);
    if(nextMasterFrame>=0&&masterFrame!=nextMasterFrame)return rejectOffer(Rejection.DISCONTINUITY);
    for(int i=0;i<frames;i++){int target=(int)((at+i)%capacity)*2;pcm[target]=input[i*2];pcm[target+1]=input[i*2+1];}
    nextMasterFrame=masterFrame+frames;write=at+frames;return true;
  }
  int read(short[] output,int maxFrames){
    if(maxFrames<0||(long)maxFrames*2>output.length)throw new IllegalArgumentException("Invalid PCM read range");
    if(closed)return 0;
    long epoch=captureEpoch;
    if(captureSuspended){
      read=write;consumerEpoch=epoch;
      // Only the consumer can release capture, after discarding old occupancy.
      // Render offers keep being skipped until this acknowledgment; no render waits.
      if(resumeRequested){resumeRequested=false;captureSuspended=false;}
      return 0;
    }
    if(consumerEpoch!=epoch){read=write;consumerEpoch=epoch;}
    long at=read;int frames=(int)Math.min(maxFrames,write-at);
    for(int i=0;i<frames;i++){int source=(int)((at+i)%capacity)*2;output[i*2]=pcm[source];output[i*2+1]=pcm[source+1];}
    read=at+frames;return frames;
  }
  int frames(){long consumed=read;return closed?0:(int)Math.max(0,Math.min(capacity,write-consumed));}
  void close(){closed=true;}
  void reject(int frames){rejected+=frames;}
  long rejectedFrames(){return rejected;}
}
