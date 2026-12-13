package cloud.gitwide.ampverse;

import java.util.OptionalDouble;
import java.util.concurrent.CancellationException;
import java.util.function.BooleanSupplier;
import org.json.JSONObject;

/** Immutable control-path snapshots for the shared policy. No scheduling or audio ownership. */
final class PhoneSourceTiming {
    enum Timing {
        IMMEDIATE(0),BEAT(1),BAR(2),PHRASE_8(3),PHRASE_16(4),PHRASE_32(5);
        final int nativeValue;
        Timing(int value) { nativeValue=value; }
    }
    static final class Clock {
        final boolean variable;
        final double duration,bpm,offset,bar,phrase;
        final double[] beats,bars;
        private Clock(JSONObject preparation,String currentSource,PhoneBeatClock events) {
            PhoneBeatClock.requireCurrentSource(preparation,currentSource);
            variable=events!=null;
            phrase=anchor(preparation,"mix_phrase_anchor");
            bar=anchor(preparation,"mix_bar_anchor");
            if(variable) {
                duration=events.duration(); beats=events.beats(); bars=events.downbeats();
                bpm=Double.NaN; offset=Double.NaN;
            } else {
                if(!reliableScalar(preparation)) throw new IllegalArgumentException("Scalar partner has no reliable approved timing.");
                bpm=number(preparation.opt("bpm")); offset=number(preparation.opt("beat_offset"));
                duration=Double.NaN; beats=new double[0]; bars=new double[0];
            }
        }
    }
    /** Empty explicitly means Immediate or a pair owned by the unchanged legacy scheduler.
     * An explicit invalid record throws instead of selecting the scalar path. */
    static OptionalDouble before(String outgoingPreparation,String outgoingSource,String incomingPreparation,String incomingSource,
                                 double entry,double desired,Timing timing,double outgoingRate,double incomingRate,BooleanSupplier current) {
        ensureCurrent(current);
        if(timing==null || !Double.isFinite(entry) || entry<0 || !Double.isFinite(desired) || desired<0
            || !Double.isFinite(outgoingRate) || outgoingRate<=0 || !Double.isFinite(incomingRate) || incomingRate<=0)
            throw new IllegalArgumentException("Invalid source-time alignment request.");
        if(timing==Timing.IMMEDIATE) { ensureCurrent(current); return OptionalDouble.empty(); }
        JSONObject outgoing=PhoneBeatClock.preparation(outgoingPreparation),incoming=PhoneBeatClock.preparation(incomingPreparation);
        PhoneBeatClock a=PhoneBeatClock.read(outgoing,outgoingSource),b=PhoneBeatClock.read(incoming,incomingSource);
        if(a==null&&b==null) { ensureCurrent(current); return OptionalDouble.empty(); }
        Clock out=new Clock(outgoing,outgoingSource,a),next=new Clock(incoming,incomingSource,b);
        double at=SharedDjLogic.sourceBoundary(out.beats,out.bars,next.beats,next.bars,
            out.variable,next.variable,out.duration,next.duration,out.bpm,out.offset,out.bar,out.phrase,
            next.bpm,next.offset,next.bar,next.phrase,entry,desired,timing.nativeValue,outgoingRate,incomingRate);
        if(!Double.isFinite(at)||at<0||at>desired+1e-9) throw new IllegalStateException("Native source timing returned an invalid launch.");
        ensureCurrent(current);
        return OptionalDouble.of(at);
    }
    private static void ensureCurrent(BooleanSupplier current) {
        if(current==null) throw new IllegalArgumentException("Source timing requires an owner generation check.");
        if(!current.getAsBoolean()) throw new CancellationException("Source timing request is no longer current.");
    }
    static boolean reliableScalar(JSONObject preparation) {
        if(preparation.has(PhoneBeatClock.FIELD)
            || Boolean.FALSE.equals(preparation.opt("grid_reviewed"))) return false;
        double bpm=number(preparation.opt("bpm")),offset=number(preparation.opt("beat_offset"));
        if(!Double.isFinite(bpm)||bpm<40||bpm>300||!Double.isFinite(offset)||offset<0) return false;
        JSONObject analysis=preparation.optJSONObject("analysis");
        if(Boolean.TRUE.equals(preparation.opt("manual_override"))
            ||analysis!=null&&Boolean.TRUE.equals(analysis.opt("reviewed"))) return true;
        if(analysis==null) return false;
        double confidence=number(analysis.opt("tempo_confidence"));
        if(!Double.isFinite(confidence)) return false;
        Object quality=preparation.opt("rhythm_quality");
        if(quality==null) return confidence>=.65;
        if(!(quality instanceof JSONObject)) return false;
        JSONObject measured=(JSONObject)quality;
        Object windows=measured.opt("windows");
        return confidence>=.5&&Boolean.TRUE.equals(measured.opt("stable"))
            &&(windows instanceof Integer||windows instanceof Long)&&((Number)windows).longValue()>=3;
    }
    private static double anchor(JSONObject preparation,String field) {
        double value=number(preparation.opt(field));
        return value>=0?value:Double.NaN;
    }
    private static double number(Object value) {
        return value instanceof Number&&Double.isFinite(((Number)value).doubleValue())?((Number)value).doubleValue():Double.NaN;
    }
}
