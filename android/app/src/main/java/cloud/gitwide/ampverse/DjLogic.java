package cloud.gitwide.ampverse;

import androidx.media3.common.MediaItem;
import java.util.*;
import org.json.JSONObject;

/** Lightweight decision policy over desktop-prepared data; no analysis or audio ownership. */
final class DjLogic {
    static long cueIn(MediaItem item){double value=DjEngine.preparation(item).optDouble("cue_in",0);return Double.isFinite(value)?Math.max(0,(long)(value*1000)):0;}
    static long cueOut(MediaItem item,long duration){double seconds=DjEngine.preparation(item).optDouble("cue_out",-1);long end=Double.isFinite(seconds)?(long)(seconds*1000):-1;return end>cueIn(item)?(duration>0?Math.min(duration,end):end):duration;}
    static long entry(MediaItem item,JSONObject rules){return PhoneSmartRules.entry(item,rules);}
    static List<MediaItem> repeatCandidates(List<MediaItem> source,Collection<String> recent,String current,int avoid){return PhoneSmartRules.repeatCandidates(source,recent,current,avoid);}
    /** One pass over already eligible songs, using the shared tempo/key/energy scoring. */
    static final class Scored {final MediaItem item;final double score;Scored(MediaItem item,double score){this.item=item;this.score=score;}}
    static final class Selection {final MediaItem item;final List<Scored> candidates;final double target;final String error;Selection(MediaItem item,List<Scored> candidates,double target){this(item,candidates,target,"");}Selection(MediaItem item,List<Scored> candidates,double target,String error){this.item=item;this.candidates=Collections.unmodifiableList(candidates);this.target=target;this.error=error;}}
    static MediaItem replacement(android.content.Context context,MediaItem outgoing,List<MediaItem> candidates,JSONObject rules,Collection<MediaItem> recent,Collection<MediaItem> loaded){return rank(context,outgoing,candidates,rules,recent,loaded).item;}
    static Selection rank(android.content.Context context,MediaItem outgoing,List<MediaItem> candidates,JSONObject rules,Collection<MediaItem> recent,Collection<MediaItem> loaded){
        return rank(context,outgoing,candidates,rules,recent,loaded,Double.NaN,1);
    }
    static Selection rank(android.content.Context context,MediaItem outgoing,List<MediaItem> candidates,JSONObject rules,Collection<MediaItem> recent,Collection<MediaItem> loaded,double exitSeconds,double outgoingRate){
        List<Scored> scored=new ArrayList<>();
        MediaItem best=null;double bestCost=Double.POSITIVE_INFINITY;
        Set<String> blocked=new HashSet<>(PhoneSongIdentity.keys(outgoing)),heard=new HashSet<>();
        for(MediaItem item:loaded)blocked.addAll(PhoneSongIdentity.keys(item));
        for(MediaItem item:recent)heard.addAll(PhoneSongIdentity.keys(item));
        android.content.SharedPreferences details=context.getSharedPreferences("phone-track-details",0);
        double fromTempo=outgoing==null?0:PhonePlaylists.bpm(context,outgoing),fromEnergy=outgoing==null?Double.NaN:PhonePlaylists.knownEnergy(context,outgoing);
        JSONObject outgoingPreparation=outgoing==null?new JSONObject():DjEngine.preparation(outgoing);
        PhoneKeyTimeline.Key fromKey;
        try{
            if(!Double.isFinite(exitSeconds)){JSONObject a=outgoingPreparation.optJSONObject("analysis");exitSeconds=outgoingPreparation.optDouble("cue_out",a==null?outgoingPreparation.optDouble("cue_in",0):a.optDouble("duration",0));}
            String manual=outgoing==null?"":details.getString(outgoing.mediaId+":key","");
            fromKey=manual.isEmpty()?PhoneKeyTimeline.before(outgoingPreparation,exitSeconds):new PhoneKeyTimeline.Key(PhoneKeyTimeline.keyCode(manual),1);
        }catch(IllegalArgumentException error){return new Selection(null,scored,Double.NaN,error.getMessage());}
        int invalidKeys=0;
        double target=rules.optDouble("energy",-1);if(!Double.isFinite(target)||target<0||target>1)target=fromEnergy;
        String style=rules.optString("style","steady");
        boolean reviewContent=PhoneSmartRules.requiresContent(rules);
        for(MediaItem item:candidates){
            if(reviewContent&&!PhoneSmartRules.allowsContent(DjEngine.preparation(item),rules))continue;
            Set<String> identity=PhoneSongIdentity.keys(item);
            if(!Collections.disjoint(identity,blocked)||!Collections.disjoint(identity,heard))continue;
            double energy=PhoneMixSections.sectionEnergy(DjEngine.preparation(item),entry(item,rules));
            if(!Double.isFinite(energy))energy=PhonePlaylists.knownEnergy(context,item);
            PhoneKeyTimeline.Key incomingKey;
            try{
                String manual=details.getString(item.mediaId+":key","");
                incomingKey=manual.isEmpty()?PhoneKeyTimeline.at(DjEngine.preparation(item),entry(item,rules)/1000.):new PhoneKeyTimeline.Key(PhoneKeyTimeline.keyCode(manual),1);
            }catch(IllegalArgumentException error){invalidKeys++;android.util.Log.w("AMP Verse","Skipping invalid incoming key timeline: "+error.getMessage());continue;}
            double incomingRate=SharedDjLogic.tempoRate(fromTempo,outgoingRate,PhonePlaylists.bpm(context,item),.08);
            double cost=SharedDjLogic.pairCostWithContext(fromTempo,PhonePlaylists.bpm(context,item),fromEnergy,energy,target,fromKey.code,incomingKey.code,fromKey.confidence,incomingKey.confidence,outgoingRate,incomingRate);
            if(Double.isFinite(fromEnergy)&&Double.isFinite(energy)){if(style.equalsIgnoreCase("hype"))cost+=Math.max(0,fromEnergy-energy);if(style.equalsIgnoreCase("chill"))cost+=Math.max(0,energy-fromEnergy);}
            if(PhoneSmartRules.contains(rules.optJSONArray("preferred"),item.mediaId))cost-=.15;
            if(Double.isFinite(cost))scored.add(new Scored(item,cost));
            if(cost<bestCost){bestCost=cost;best=item;}
        }
        scored.sort(Comparator.comparingDouble(value->value.score));
        return new Selection(best,new ArrayList<>(scored.subList(0,Math.min(20,scored.size()))),target,best==null&&invalidKeys>0?"The next songs have invalid key analysis. Review them or choose a song manually.":"");
    }
    static float tempoRatio(MediaItem outgoing,MediaItem incoming,float outgoingSpeed){
        double a=DjEngine.preparation(outgoing).optDouble("bpm",0),b=DjEngine.preparation(incoming).optDouble("bpm",0);
        return (float)SharedDjLogic.tempoRate(a,outgoingSpeed,b,.08);
    }
}
