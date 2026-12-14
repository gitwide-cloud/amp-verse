package cloud.gitwide.ampverse;

import org.json.*;
import java.util.Locale;

/** Consumes the offline engine's portable decisions. No phone-side analysis. */
final class PhoneMixSections {
    private static Object field(JSONObject p,String key){JSONObject nested=p.optJSONObject("extensions");return p.has(key)?p.opt(key):nested==null?null:nested.opt(key);}
    private static JSONObject object(JSONObject p,String key){Object value=field(p,key);return value instanceof JSONObject?(JSONObject)value:null;}
    private static boolean version(JSONObject profile,long expected){Object value=profile==null?null:profile.opt("version");return (value instanceof Integer||value instanceof Long)&&((Number)value).longValue()==expected;}
    static boolean comparableProfile(JSONObject p){JSONObject profile=object(p,"energy_profile");return version(profile,2)||version(profile,3);}
    private static double validEnergy(JSONObject p,String key){Object measured=field(p,key);double value=measured instanceof Number?((Number)measured).doubleValue():Double.NaN;return Double.isFinite(value)&&value>=0&&value<=1?value:Double.NaN;}
    static double trackEnergy(JSONObject p){
        JSONObject analysis=object(p,"analysis"),profile=object(p,"energy_profile");
        if("manual".equals(field(p,"energy_source")))return validEnergy(p,"energy");
        if(field(p,"perceptual_energy")!=null)return validEnergy(p,"perceptual_energy");
        String engine=analysis==null?"":analysis.optString("engine");
        boolean legacy=version(profile,1)||engine.matches("amp-prep-heuristic-[1-5]");
        boolean protectedValue=Boolean.TRUE.equals(field(p,"manual_override"))||analysis!=null&&analysis.optBoolean("reviewed");
        return legacy&&!protectedValue?Double.NaN:validEnergy(p,"energy");
    }
    static double sectionEnergy(JSONObject p,long milliseconds){
        if(milliseconds<0||!comparableProfile(p))return Double.NaN;
        JSONObject profile=object(p,"energy_profile");double seconds=milliseconds/1000.;
        double duration=profile.optDouble("duration",Double.NaN);if(!Double.isFinite(duration)||seconds>=duration)return Double.NaN;
        JSONArray sections=profile.optJSONArray("sections");
        if(sections!=null)for(int i=0;i<sections.length();i++){JSONObject section=sections.optJSONObject(i);if(section!=null&&seconds>=section.optDouble("start",Double.NaN)&&seconds<section.optDouble("end",Double.NaN)){double value=section.optDouble("energy",Double.NaN);return Double.isFinite(value)&&value>=0&&value<=1?value:Double.NaN;}}
        JSONArray curve=profile.optJSONArray("curve");double step=profile.optDouble("step",Double.NaN);
        if(curve==null||!Double.isFinite(step)||step<=0)return Double.NaN;
        double value=curve.optDouble((int)(seconds/step),Double.NaN);return Double.isFinite(value)&&value>=0&&value<=1?value:Double.NaN;
    }
    private static boolean hype(JSONObject rules){return rules.optString("style","Steady").equalsIgnoreCase("Hype");}
    private static double end(JSONObject p){return p.optDouble("cue_out",p.optJSONObject("analysis")==null?Double.POSITIVE_INFINITY:p.optJSONObject("analysis").optDouble("duration",Double.POSITIVE_INFINITY));}
    private static JSONObject plan(JSONObject p){
        JSONObject plan=object(p,"auto_mix_sections"),analysis=object(p,"analysis");
        JSONArray manual=p.optJSONArray("manual_cues");
        if(p.optBoolean("manual_override")||manual!=null&&manual.length()>0||analysis!=null&&analysis.optBoolean("reviewed")||Boolean.FALSE.equals(field(p,"energy_section_mixing"))||plan==null||!comparableProfile(p))return null;
        double duration=plan.optDouble("duration",Double.NaN),entry=plan.optDouble("entry",Double.NaN);
        double measured=analysis==null?Double.NaN:analysis.optDouble("duration",Double.NaN),passage=plan.optDouble("minimum_passage",Double.NaN);
        if(plan.optInt("version")!=1||!plan.optString("method").equals("amp-section-activity-1")||!(plan.optString("engine").equals("amp-prep-heuristic-6")||plan.optString("engine").equals("amp-prep-heuristic-7"))||!Double.isFinite(duration)||duration<=0||duration>21600||analysis==null||!analysis.optString("engine").equals(plan.optString("engine"))||!Double.isFinite(measured)||Math.abs(measured-duration)>.01||!Double.isFinite(entry)||entry<0||entry>=duration||!Double.isFinite(passage)||passage<12||passage>120||entry+passage>duration||entry+passage>end(p))return null;
        return plan;
    }
    private static boolean exitKind(String kind){return kind.equals("drop_end")||kind.equals("chorus_end")||kind.equals("mix_out")||kind.equals("section_end");}
    static long entry(JSONObject p,JSONObject rules,long prepared){
        if(!hype(rules))return prepared;
        double end=end(p),marked=Double.POSITIVE_INFINITY;
        JSONArray cues=p.optJSONArray("manual_cues");
        if(rules.optBoolean("use_manual_cues",true)&&cues!=null)for(int i=0;i<cues.length();i++){
            JSONObject cue=cues.optJSONObject(i);if(cue==null)continue;
            String kind=cue.optString("kind"),label=cue.optString("label").toLowerCase(Locale.ROOT);
            boolean exit=exitKind(kind)||label.matches(".*\\b(end|out|outro)\\b.*");
            boolean hook=kind.equals("drop")||kind.equals("hook")||kind.equals("chorus")||kind.equals("chorus_start")||label.contains("drop")||label.contains("hook")||label.contains("chorus");
            double seconds=cue.optDouble("seconds",Double.NaN);
            if(!exit&&hook&&Double.isFinite(seconds)&&seconds>=prepared/1000.&&seconds<end)marked=Math.min(marked,seconds);
        }
        if(Double.isFinite(marked))return (long)(marked*1000);
        JSONObject plan=plan(p);if(plan==null)return prepared;
        double at=plan.optDouble("entry",Double.NaN);
        return at>=prepared/1000.&&at<end?(long)(at*1000):prepared;
    }
    static long exit(JSONObject p,JSONObject rules,long loadedEntry,long preparedEnd,double fadeSeconds){
        if(!hype(rules)||preparedEnd<=0)return preparedEnd;
        JSONObject plan=plan(p);if(plan==null)return preparedEnd;
        double at=plan.optDouble("exit",Double.NaN),entry=Math.max(loadedEntry/1000.,plan.optDouble("entry",0));
        double passage=plan.optDouble("minimum_passage",Double.NaN);
        JSONArray candidates=plan.optJSONArray("exit_candidates");
        if(candidates!=null){
            if(!Double.isFinite(fadeSeconds)||fadeSeconds<0||candidates.length()>16384)return preparedEnd;
            double previous=-1,selected=Double.NaN;
            for(int i=0;i<candidates.length();i++){
                double candidate=candidates.optDouble(i,Double.NaN);
                if(!Double.isFinite(candidate)||candidate<=previous||candidate<0||candidate>plan.optDouble("duration"))return preparedEnd;
                previous=candidate;
                if(!Double.isFinite(selected)&&candidate>=entry+passage+fadeSeconds&&candidate<=preparedEnd/1000.)selected=candidate;
            }
            return Double.isFinite(selected)?(long)(selected*1000):preparedEnd;
        }
        if(plan.has("exit_candidates"))return preparedEnd;
        if(!Double.isFinite(at)||!Double.isFinite(fadeSeconds)||fadeSeconds<0||at<entry+passage+fadeSeconds||at>preparedEnd/1000.)return preparedEnd;
        return (long)(at*1000);
    }
}
