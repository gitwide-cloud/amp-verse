package cloud.gitwide.ampverse;

import java.util.concurrent.CancellationException;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

/** Pure JNI decisions: no device playback, settings, library or network writes. */
public class SourceTimingNativeDeviceTest {
    private static final String SOURCE="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    private JSONObject variable() throws Exception {
        return new JSONObject().put("source_sha256",SOURCE).put("bpm",200).put("beat_offset",0.)
            .put(PhoneBeatClock.FIELD,new JSONObject().put("version",1).put("reviewed",true).put("source_sha256",SOURCE)
                .put("grid",new JSONObject().put("duration",8.)
                    .put("beats",new JSONArray(new double[]{0.2,0.7,1.3,2.,2.8,3.7,4.7}))
                    .put("downbeats",new JSONArray(new double[]{0.2,2.8}))));
    }
    private String nested(int arrays) {
        StringBuilder raw=new StringBuilder("{\"extra\":");
        for(int i=0;i<arrays;i++)raw.append('[');
        raw.append('0');
        for(int i=0;i<arrays;i++)raw.append(']');
        return raw.append('}').toString();
    }
    @Test public void actualAndroidParserGetsOnlyBoundedStandardSyntax() throws Exception {
        assertNotNull(PhoneBeatClock.preparation(nested(PreparationJsonBounds.MAX_DEPTH-1)));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation(nested(PreparationJsonBounds.MAX_DEPTH)));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation(nested(10000)));
        assertEquals("[{}]",PhoneBeatClock.preparation("{\"text\":\"[{}]\"}").getString("text"));
        assertThrows(IllegalArgumentException.class,()->PhoneBeatClock.preparation("{'text':'legacy'}"));
    }
    @Test public void onlyCanonicalScalarQualityAndAnchorsGrantTimingAuthority() throws Exception {
        JSONObject out=variable(),scalar=new JSONObject().put("source_sha256",SOURCE)
            .put("bpm",60./.9).put("beat_offset",0.).put("manual_override",true)
            .put("extensions",new JSONObject().put("mix_bar_anchor",0.));
        assertThrows(RuntimeException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,2.8,PhoneSourceTiming.Timing.BAR,1.,1.,()->true));
        scalar.put("mix_bar_anchor",0.);
        assertEquals(2.8,PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,2.8,PhoneSourceTiming.Timing.BAR,1.,1.,()->true).getAsDouble(),1e-9);
        JSONObject measured=new JSONObject().put("source_sha256",SOURCE).put("bpm",60./.9).put("beat_offset",0.)
            .put("analysis",new JSONObject().put("tempo_confidence",.5))
            .put("extensions",new JSONObject().put("rhythm_quality",new JSONObject().put("stable",true).put("windows",3)));
        assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,measured.toString(),SOURCE,0.,3.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
        JSONArray beats=new JSONArray(),bars=new JSONArray();
        for(int i=0;i<=16;i++)beats.put(i*.5);
        for(int i=0;i<=4;i++)bars.put(i*2.);
        out.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").put("beats",beats).put("downbeats",bars);
        out.put("mix_phrase_anchor",0.);
        scalar.put("bpm",120.).remove("mix_bar_anchor");
        scalar.put("extensions",new JSONObject().put("mix_phrase_anchor",0.));
        assertThrows(RuntimeException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,4.1,PhoneSourceTiming.Timing.PHRASE_8,1.,1.,()->true));
        scalar.put("mix_phrase_anchor",0.);
        assertEquals(4.,PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,4.1,PhoneSourceTiming.Timing.PHRASE_8,1.,1.,()->true).getAsDouble(),1e-9);
    }
    @Test public void sharedPolicyUsesObservedIntervalsInsteadOfDisplayedBpm() throws Exception {
        JSONObject out=variable(),next=variable().put("bpm",40);
        for(int i=0;i<50;i++) assertEquals(2.8,PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BEAT,1.,2./3.,()->true).getAsDouble(),1e-9);
        assertThrows(RuntimeException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
        assertEquals(2.8,PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BEAT,1.,2./3.,()->true).getAsDouble(),1e-9);
    }
    @Test public void approvedScalarPartnerUsesTheSameLocalIntervalDecision() throws Exception {
        JSONObject out=variable(),scalar=new JSONObject().put("source_sha256",SOURCE)
            .put("bpm",60./.9).put("beat_offset",0.).put("manual_override",true);
        assertEquals(2.8,PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,3.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true).getAsDouble(),1e-9);
        scalar.put("grid_reviewed",false);
        assertThrows(IllegalArgumentException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,scalar.toString(),SOURCE,0.,3.,PhoneSourceTiming.Timing.BEAT,1.,1.,()->true));
    }
    @Test public void staleOwnerGenerationsNeverYieldAUsablePlan() throws Exception {
        JSONObject out=variable(),next=variable();
        assertThrows(CancellationException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BEAT,1.,2./3.,()->false));
        AtomicInteger checks=new AtomicInteger();
        assertThrows(CancellationException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BEAT,1.,2./3.,()->checks.incrementAndGet()==1));
        assertEquals(2,checks.get());
    }
    private double direct(double[] out,double[] outBars,double[] next,double[] nextBars,int mode) {
        return SharedDjLogic.sourceBoundary(out,outBars,next,nextBars,true,true,600.,600.,
            Double.NaN,Double.NaN,Double.NaN,Double.NaN,Double.NaN,Double.NaN,Double.NaN,Double.NaN,
            0.,1.,mode,1.,1.);
    }
    @Test public void nativeCopiesRejectNullOversizeMalformedAndInvalidModeInputs() {
        double[] beats={0.,.5,1.,1.5},bars={0.,1.};
        assertThrows(RuntimeException.class,()->direct(null,bars,beats,bars,1));
        assertThrows(RuntimeException.class,()->direct(new double[30001],bars,beats,bars,1));
        assertThrows(RuntimeException.class,()->direct(new double[]{0.,Double.NaN},bars,beats,bars,1));
        assertThrows(RuntimeException.class,()->direct(new double[]{.5,0.},bars,beats,bars,1));
        assertThrows(RuntimeException.class,()->direct(beats,bars,beats,bars,99));
        assertEquals(1.,direct(beats,bars,beats,bars,1),1e-9);
    }
    @Test public void exactEventCapWorksAndMissingBarsStayUnknown() throws Exception {
        double[] beats=new double[30000]; for(int i=0;i<beats.length;i++)beats[i]=i*.01;
        assertEquals(1.,direct(beats,new double[]{0.,1.},beats,new double[]{0.,1.},1),1e-9);
        JSONObject out=variable(),next=variable();
        out.getJSONObject(PhoneBeatClock.FIELD).getJSONObject("grid").put("downbeats",new JSONArray());
        assertThrows(RuntimeException.class,()->PhoneSourceTiming.before(out.toString(),SOURCE,next.toString(),SOURCE,.7,3.,PhoneSourceTiming.Timing.BAR,1.,2./3.,()->true));
    }
}
