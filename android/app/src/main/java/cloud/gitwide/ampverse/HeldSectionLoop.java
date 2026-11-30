package cloud.gitwide.ampverse;

/** Playback positions, not wall time: buffering/pauses do not enlarge a loop. */
final class HeldSectionLoop {
    final String source;
    final long start;
    long end=-1;
    HeldSectionLoop(String source,long start){this.source=source;this.start=Math.max(0,start);}
    boolean finish(long position,long duration){end=duration>0?Math.min(position,duration-1):position;if(end-start<150){end=-1;return false;}return true;}
    boolean active(){return end>start;}
}
