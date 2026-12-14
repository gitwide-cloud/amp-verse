package cloud.gitwide.ampverse;
/** JNI adapter only. Algorithms live in crates/amp-dj-policy for every platform. */
final class SharedDjLogic {
    static {System.loadLibrary("amp_dj_policy");if(version()!=1)throw new IllegalStateException("Unsupported DJ Logic version");}
    static native int version();
    private static native double styleTarget(int style,double progress);
    static double styleTarget(String style,double progress){return styleTarget(style.equalsIgnoreCase("Hype")?1:style.equalsIgnoreCase("Chill")?2:0,progress);}
    static native double tempoRate(double outgoing,double rate,double incoming,double limit);
    static native double distance(double outgoing,double incoming);
    static native double boundary(double anchor,double period,double position);
    /** Control path only; native refusals throw and never represent a zero-time launch. */
    static native double sourceBoundary(double[] outgoingBeats,double[] outgoingBars,double[] incomingBeats,double[] incomingBars,
        boolean outgoingVariable,boolean incomingVariable,double outgoingDuration,double incomingDuration,
        double outgoingBpm,double outgoingOffset,double outgoingBar,double outgoingPhrase,
        double incomingBpm,double incomingOffset,double incomingBar,double incomingPhrase,
        double entry,double desired,int timing,double outgoingRate,double incomingRate);
    static native double fade(double requested,double remaining);
    static native double pairCostWithContext(double a,double b,double ae,double be,double target,int ak,int bk,double ac,double bc,double outgoingRate,double incomingRate);
    static native double pairCost(double a,double b,double ae,double be,double target,int ak,int bk);
    static int keyCode(String key){return PhoneKeyTimeline.keyCode(key);}

}
