package cloud.gitwide.ampverse;

import android.content.Context;
import androidx.media3.common.MediaItem;
import java.util.UUID;
import java.util.ArrayDeque;
import org.json.*;

/** Snapshot evidence on audible handoff events, never on loading/staging. */
final class PhoneMixReportCapture {
    private final Context context;
    final PhoneMixReports reports;
    private String activeId,recentId;
    private LimiterReport activeLimiter;
    private final ArrayDeque<RunnableEnd> pending=new ArrayDeque<>();
    private boolean closing,closed;
    private static final class RunnableEnd {
        final String id,phase;final double exit;final Double energy;final JSONObject limiter;
        RunnableEnd(String id,String phase,double exit,Double energy,JSONObject limiter){this.id=id;this.phase=phase;this.exit=exit;this.energy=energy;this.limiter=limiter;}
    }
    PhoneMixReportCapture(Context context){this.context=context;reports=new PhoneMixReports(context);reports.onChanged(this::drain);}
    private void drain(){while(!pending.isEmpty()){RunnableEnd end=pending.peek();if(!reports.end(end.id,end.phase,end.exit,end.energy,end.limiter))return;pending.remove();}if(closing&&!closed){closed=true;reports.close();}}
    private static JSONObject song(MediaItem item)throws JSONException {
        if(item==null||item.localConfiguration==null)throw new JSONException("Missing transition song");
        String path=item.localConfiguration.uri.toString();
        CharSequence title=item.mediaMetadata.title,artist=item.mediaMetadata.artist;
        return new JSONObject().put("id",item.mediaId.isEmpty()?path:item.mediaId)
            .put("title",title==null||title.length()==0?"Untitled":title.toString())
            .put("artist",artist==null?JSONObject.NULL:artist.toString()).put("path",path);
    }
    private Double energy(MediaItem item,double seconds){
        double value=PhoneMixSections.sectionEnergy(DjEngine.preparation(item),(long)(seconds*1000));
        if(!Double.isFinite(value))value=PhonePlaylists.knownEnergy(context,item);
        return Double.isFinite(value)?1+9*Math.max(0,Math.min(1,value)):null;
    }
    String begin(MediaItem outgoing,MediaItem incoming,long exit,long entry,String style,float master,boolean automatic,DjLogic.Selection selection,int outgoingSide,int incomingSide){
        if(closing||!reports.ready()||pending.size()>=500)return reports.status();
        try{
            String id=UUID.randomUUID().toString();
            boolean ranked=automatic&&selection!=null&&selection.item!=null&&selection.item.mediaId.equals(incoming.mediaId);
            JSONArray candidates=new JSONArray();
            if(ranked)for(DjLogic.Scored candidate:selection.candidates)candidates.put(new JSONObject().put("song",song(candidate.item)).put("score",candidate.score));
            OwnedAudioOutput output=PlaybackService.ownedOutput();
            OwnedPcmMixer mixer=output==null||!output.ready()?null:output.mixer;
            StreamLoudness outgoingGain=mixer==null?null:mixer.sourceLoudness(outgoingSide==0?OwnedPcmMixer.Source.DECK_A:OwnedPcmMixer.Source.DECK_B);
            StreamLoudness incomingGain=mixer==null?null:mixer.sourceLoudness(incomingSide==0?OwnedPcmMixer.Source.DECK_A:OwnedPcmMixer.Source.DECK_B);
            if(outgoingGain!=null&&!outgoingGain.mediaId.equals(StreamLoudness.identity(outgoing)))outgoingGain=null;
            if(incomingGain!=null&&!incomingGain.mediaId.equals(StreamLoudness.identity(incoming)))incomingGain=null;
            LimiterReport limiter=mixer==null?null:new LimiterReport(mixer);
            JSONObject record=new JSONObject().put("id",id).put("timestamp_ms",System.currentTimeMillis())
                .put("phase","active").put("outgoing",song(outgoing)).put("incoming",song(incoming)).put("style",style)
                .put("technique",JSONObject.NULL).put("technique_reason","Android volume crossfade; no transition effect applied")
                .put("skipped_techniques",new JSONArray()).put("target_energy",ranked&&Double.isFinite(selection.target)?1+9*selection.target:JSONObject.NULL)
                .put("outgoing_energy",nullable(energy(outgoing,exit/1000.))).put("incoming_energy",nullable(energy(incoming,entry/1000.)))
                .put("exit_seconds",exit/1000.).put("entry_seconds",entry/1000.)
                .put("outgoing_gain_db",appliedGain(master,outgoingGain,output==null)).put("incoming_gain_db",appliedGain(master,incomingGain,output==null))
                .put("outgoing_loudness_known",outgoingGain!=null&&outgoingGain.gainDb!=null)
                .put("incoming_loudness_known",incomingGain!=null&&incomingGain.gainDb!=null)
                .put("output_path",output==null?"legacy_android_mixer":mixer==null?"owned_output_unavailable":"owned_limited")
                .put("limiter",JSONObject.NULL).put("candidates",candidates)
                .put("selection_reason",ranked?"Lowest eligible tempo/key/entry-energy cost":automatic?"Existing playlist order or explicit request; no matching live ranking trace":"Direct deck handoff; no candidate ranking")
                .put("flag",JSONObject.NULL);
            if(reports.record(record)){activeId=id;recentId=id;activeLimiter=limiter;return null;}
            return reports.status();
        }catch(JSONException error){return "Mix report could not be recorded: "+error.getMessage();}
    }
    private static Object appliedGain(float master,StreamLoudness snapshot,boolean legacy){return master>0&&(legacy||snapshot!=null)?20*Math.log10(master)+(snapshot==null||snapshot.gainDb==null?0:snapshot.gainDb):JSONObject.NULL;}
    private static Object nullable(Double value){return value==null?JSONObject.NULL:value;}
    void end(MediaItem outgoing,long exit,boolean completed){
        if(activeId==null)return;
        // Retry only on worker completion events; no timer and no blocking playback.
        JSONObject limiter=null;
        try{if(activeLimiter!=null)limiter=activeLimiter.finish();}catch(JSONException invalid){limiter=new JSONObject(java.util.Collections.singletonMap("error","Limiter telemetry could not be encoded"));}
        pending.add(new RunnableEnd(activeId,completed?"completed":"cancelled",exit/1000.,energy(outgoing,exit/1000.),limiter));activeId=null;activeLimiter=null;drain();
    }
    boolean flag(String reason){String id=recentId==null?reports.lastId():recentId;return id!=null&&reports.flag(id,reason);}
    boolean hasHistory(){return recentId!=null||reports.lastId()!=null;}
    void close(){closing=true;drain();}
}
