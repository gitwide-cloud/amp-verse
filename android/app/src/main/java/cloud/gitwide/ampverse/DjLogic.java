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
    static final class Selection {final MediaItem item;final List<Scored> candidates;final double target;Selection(MediaItem item,List<Scored> candidates,double target){this.item=item;this.candidates=Collections.unmodifiableList(candidates);this.target=target;}}
    static MediaItem replacement(android.content.Context context,MediaItem outgoing,List<MediaItem> candidates,JSONObject rules,Collection<MediaItem> recent,Collection<MediaItem> loaded){return rank(context,outgoing,candidates,rules,recent,loaded).item;}
    static Selection rank(android.content.Context context,MediaItem outgoing,List<MediaItem> candidates,JSONObject rules,Collection<MediaItem> recent,Collection<MediaItem> loaded){
        List<Scored> scored=new ArrayList<>();
        MediaItem best=null;double bestCost=Double.POSITIVE_INFINITY;
        Set<String> blocked=new HashSet<>(PhoneSongIdentity.keys(outgoing)),heard=new HashSet<>();
        for(MediaItem item:loaded)blocked.addAll(PhoneSongIdentity.keys(item));
        for(MediaItem item:recent)heard.addAll(PhoneSongIdentity.keys(item));
        android.content.SharedPreferences details=context.getSharedPreferences("phone-track-details",0);
        double fromTempo=outgoing==null?0:PhonePlaylists.bpm(context,outgoing),fromEnergy=outgoing==null?Double.NaN:PhonePlaylists.knownEnergy(context,outgoing);
        String fromKey=outgoing==null?"":details.getString(outgoing.mediaId+":key",DjEngine.preparation(outgoing).optString("harmonic_key",""));
        double target=rules.optDouble("energy",-1);if(!Double.isFinite(target)||target<0||target>1)target=fromEnergy;
        String style=rules.optString("style","steady");
        boolean reviewContent=PhoneSmartRules.requiresContent(rules);
        for(MediaItem item:candidates){
            if(reviewContent&&!PhoneSmartRules.allowsContent(DjEngine.preparation(item),rules))continue;
            Set<String> identity=PhoneSongIdentity.keys(item);
            if(!Collections.disjoint(identity,blocked)||!Collections.disjoint(identity,heard))continue;
            double energy=PhoneMixSections.sectionEnergy(DjEngine.preparation(item),entry(item,rules));
            if(!Double.isFinite(energy))energy=PhonePlaylists.knownEnergy(context,item);
            double cost=SharedDjLogic.pairCost(fromTempo,PhonePlaylists.bpm(context,item),fromEnergy,energy,target,SharedDjLogic.keyCode(fromKey),SharedDjLogic.keyCode(details.getString(item.mediaId+":key",DjEngine.preparation(item).optString("harmonic_key",""))));
            if(Double.isFinite(fromEnergy)&&Double.isFinite(energy)){if(style.equalsIgnoreCase("hype"))cost+=Math.max(0,fromEnergy-energy);if(style.equalsIgnoreCase("chill"))cost+=Math.max(0,energy-fromEnergy);}
            if(PhoneSmartRules.contains(rules.optJSONArray("preferred"),item.mediaId))cost-=.15;
            if(Double.isFinite(cost))scored.add(new Scored(item,cost));
            if(cost<bestCost){bestCost=cost;best=item;}
        }
        scored.sort(Comparator.comparingDouble(value->value.score));
        return new Selection(best,new ArrayList<>(scored.subList(0,Math.min(20,scored.size()))),target);
    }
    static float tempoRatio(MediaItem outgoing,MediaItem incoming,float outgoingSpeed){
        double a=DjEngine.preparation(outgoing).optDouble("bpm",0),b=DjEngine.preparation(incoming).optDouble("bpm",0);
        return (float)SharedDjLogic.tempoRate(a,outgoingSpeed,b,.08);
    }
}
