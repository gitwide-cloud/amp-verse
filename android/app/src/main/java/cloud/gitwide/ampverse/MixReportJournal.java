package cloud.gitwide.ampverse;

import org.json.*;
import java.util.*;
import java.nio.charset.StandardCharsets;

/** Read-only, bounded transition history; persistence belongs to its worker. */
final class MixReportJournal {
    static final int LIMIT=500;
    static final Set<String> REASONS=Collections.unmodifiableSet(new HashSet<>(Arrays.asList(
        "repeat_song","beats_off","bad_timing","volume_jump","energy_jump","vocal_clash")));
    private final List<JSONObject> records=new ArrayList<>();
    static MixReportJournal read(String text)throws JSONException {
        JSONObject root=new JSONObject(text);
        if(root.getInt("version")!=1)throw new JSONException("Unsupported mix report version");
        JSONArray rows=root.getJSONArray("records");
        if(rows.length()>LIMIT)throw new JSONException("Mix history exceeds its limit");
        MixReportJournal result=new MixReportJournal();
        for(int n=0;n<rows.length();n++)result.record(rows.getJSONObject(n));
        return result;
    }
    void record(JSONObject value)throws JSONException {
        JSONObject copy=new JSONObject(value.toString());
        validate(copy);
        String id=copy.getString("id");
        for(JSONObject row:records)if(id.equals(row.getString("id")))throw new JSONException("Duplicate mix identity");
        records.add(copy);
        if(records.size()>LIMIT)records.remove(0);
    }
    private static void validate(JSONObject row)throws JSONException {
        if(row.toString().getBytes(StandardCharsets.UTF_8).length>16384)throw new JSONException("Mix record exceeds its limit");
        for(String field:Arrays.asList("timestamp_ms","entry_seconds","exit_seconds","target_energy","outgoing_energy","incoming_energy","outgoing_gain_db","incoming_gain_db","flag","candidates"))if(!row.has(field))throw new JSONException("Missing "+field);
        if(row.getLong("timestamp_ms")<0||row.isNull("entry_seconds"))throw new JSONException("Invalid mix timestamp or entry");
        for(String field:Arrays.asList("id","style","selection_reason"))if(row.getString(field).isEmpty())throw new JSONException("Missing "+field);
        if(!Arrays.asList("active","completed","cancelled").contains(row.getString("phase")))throw new JSONException("Invalid mix phase");
        for(String field:Arrays.asList("outgoing","incoming"))validateSong(row.getJSONObject(field));
        JSONArray candidates=row.getJSONArray("candidates");if(candidates.length()>20)throw new JSONException("Too many mix candidates");
        for(int n=0;n<candidates.length();n++){
            JSONObject candidate=candidates.getJSONObject(n);validateSong(candidate.getJSONObject("song"));
            if(!candidate.has("score")||!candidate.isNull("score")&&!Double.isFinite(candidate.getDouble("score")))throw new JSONException("Invalid candidate score");
        }
        for(String field:Arrays.asList("outgoing_gain_db","incoming_gain_db"))if(!row.isNull(field)&&!Double.isFinite(row.getDouble(field)))throw new JSONException("Invalid deck gain");
        for(String field:Arrays.asList("target_energy","outgoing_energy","incoming_energy"))if(!row.isNull(field)){
            double value=row.getDouble(field);if(!Double.isFinite(value)||value<1||value>10)throw new JSONException("Invalid energy");
        }
        for(String field:Arrays.asList("entry_seconds","exit_seconds"))if(!row.isNull(field)){
            double value=row.getDouble(field);if(!Double.isFinite(value)||value<0)throw new JSONException("Invalid position");
        }
        if(row.getString("phase").equals("completed")&&row.isNull("exit_seconds"))throw new JSONException("Completed mix has no exit");
        if(!row.isNull("flag")){
            JSONObject flag=row.getJSONObject("flag");
            if(flag.getLong("timestamp_ms")<0||!flag.has("reason"))throw new JSONException("Invalid flag");
            if(!flag.isNull("reason")&&!REASONS.contains(flag.getString("reason")))throw new JSONException("Invalid flag reason");
        }
        if(row.has("limiter")&&!row.isNull("limiter")){
            JSONObject meter=row.getJSONObject("limiter");
            if(meter.has("error")) {if(meter.getString("error").isEmpty())throw new JSONException("Missing limiter error");return;}
            long limited=meter.getLong("limited_frames"),heavy=meter.getLong("heavily_limited_frames");
            double maximum=meter.getDouble("session_max_reduction_db"),ceiling=meter.getDouble("ceiling_dbtp");
            if(limited<0||heavy<0||heavy>limited||!Double.isFinite(maximum)||maximum<0||!Double.isFinite(ceiling)||ceiling>0
                ||meter.getBoolean("heavy_limiting")!=(heavy>0))throw new JSONException("Invalid limiter telemetry");
        }
    }
    private static void validateSong(JSONObject song)throws JSONException {
        for(String key:Arrays.asList("id","title","path"))if(song.getString(key).isEmpty())throw new JSONException("Missing song "+key);
    }
    void end(String id,String phase,double exit,Double energy)throws JSONException {end(id,phase,exit,energy,null);}
    void end(String id,String phase,double exit,Double energy,JSONObject limiter)throws JSONException {
        if(!phase.equals("completed")&&!phase.equals("cancelled"))throw new JSONException("Invalid end phase");
        for(int n=0;n<records.size();n++)if(id.equals(records.get(n).getString("id"))){
            JSONObject update=new JSONObject(records.get(n).toString());
            update.put("phase",phase).put("exit_seconds",exit).put("outgoing_energy",energy==null?JSONObject.NULL:energy);
            if(limiter!=null)update.put("limiter",new JSONObject(limiter.toString()));
            validate(update);records.set(n,update);return;
        }
        throw new JSONException("That mix is no longer in history");
    }
    void flag(String id,String reason,long time)throws JSONException {
        if(reason!=null&&!REASONS.contains(reason))throw new JSONException("Unknown mix flag reason");
        for(int n=0;n<records.size();n++)if(id.equals(records.get(n).getString("id"))){
            JSONObject update=new JSONObject(records.get(n).toString());
            update.put("flag",new JSONObject().put("timestamp_ms",time).put("reason",reason==null?JSONObject.NULL:reason));
            validate(update);records.set(n,update);return;
        }
        throw new JSONException("That mix is no longer in history");
    }
    String lastId(){return records.isEmpty()?null:records.get(records.size()-1).optString("id");}
    String json(boolean flagged)throws JSONException {
        JSONArray rows=new JSONArray();
        for(JSONObject row:records)if(!flagged||!row.isNull("flag"))rows.put(new JSONObject(row.toString()));
        return new JSONObject().put("version",1).put("records",rows).toString();
    }
    String flaggedJson()throws JSONException {return new JSONObject(json(true)).getJSONArray("records").toString();}
    // Keep numeric fields numeric; only free text needs spreadsheet literal handling.
    private static String csvText(String value){
        int at=0;
        while(at<value.length()&&(Character.isWhitespace(value.charAt(at))||Character.isSpaceChar(value.charAt(at))||value.charAt(at)==0x85))at++;
        boolean control=!value.isEmpty()&&"\t\r\n".indexOf(value.charAt(0))>=0;
        return control||(at<value.length()&&"=+-@".indexOf(value.charAt(at))>=0)?"'"+value:value;
    }
    String csv()throws JSONException {
        StringBuilder out=new StringBuilder("id,timestamp_ms,outgoing,incoming,style,phase,entry_seconds,exit_seconds,reason,record_json\r\n");
        for(JSONObject row:records)if(!row.isNull("flag")){
            String[] values={csvText(row.getString("id")),row.optString("timestamp_ms"),csvText(row.getJSONObject("outgoing").getString("title")),csvText(row.getJSONObject("incoming").getString("title")),csvText(row.getString("style")),row.getString("phase"),row.optString("entry_seconds"),row.optString("exit_seconds"),row.getJSONObject("flag").optString("reason",""),row.toString()};
            for(int n=0;n<values.length;n++){if(n>0)out.append(',');out.append('"').append(values[n].replace("\"","\"\"")).append('"');}
            out.append("\r\n");
        }
        return out.toString();
    }
}
