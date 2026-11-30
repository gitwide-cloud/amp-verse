package cloud.gitwide.ampverse.lab;

import java.io.*;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.TimeUnit;
import java.util.regex.*;
import okhttp3.*;
import org.json.*;

/** Public single-song imports. Never guesses a CDN address or reads account credentials. */
final class SunoImport {
    static final String UNAVAILABLE="Suno has not provided a downloadable audio file for this link. Export it in Suno, then open the exported file in Lab.";
    private static final String ID="[a-fA-F0-9]{8}-[a-fA-F0-9]{4}-[a-fA-F0-9]{4}-[a-fA-F0-9]{4}-[a-fA-F0-9]{12}";
    private static boolean pageHost(String host){return Arrays.asList("suno.com","www.suno.com","suno.ai","www.suno.ai").contains(host);}
    private static boolean audioHost(String host){return host!=null&&(host.matches("cdn[0-9]+\\.suno\\.ai")||host.equals("d2lwuy8qc234o3.cloudfront.net"));}
    static boolean recognizes(String input){try{String h=URI.create(input.trim()).getHost();return pageHost(h)||audioHost(h);}catch(Exception e){return false;}}
    private static URI secure(String value){
        URI u=URI.create(value.trim());
        if(!"https".equalsIgnoreCase(u.getScheme())||u.getUserInfo()!=null||u.getPort()!=-1)throw new IllegalArgumentException("Use a secure Suno song link.");
        return u;
    }
    static String normalize(String input){
        URI u=secure(input);String path=u.getPath().replaceAll("/+$","");
        if(audioHost(u.getHost())){String id=audioId(u);return audioUrl(u.toString(),id);}
        if(!pageHost(u.getHost())||!(path.matches("/song/"+ID)||path.matches("/s/[A-Za-z0-9_-]{4,100}")))throw new IllegalArgumentException("Choose one Suno song or share link, not a profile or playlist.");
        return "https://suno.com"+(path.startsWith("/song/")?path.toLowerCase(Locale.ROOT):path);
    }
    private static String audioId(URI u){String file=u.getPath().substring(u.getPath().lastIndexOf('/')+1);if(!file.matches(ID+"\\.(mp3|m4a|wav)"))throw new IllegalArgumentException(UNAVAILABLE);return file.substring(0,36);}
    static String audioUrl(String input,String id){
        URI u=secure(input);
        if(!audioHost(u.getHost())||!audioId(u).equalsIgnoreCase(id))throw new IllegalArgumentException(UNAVAILABLE);
        return u.toString();
    }
    static final class Song {
        final String audio,title,source; final double duration;
        Song(String audio,String title,String source,double duration){this.audio=audio;this.title=title;this.source=source;this.duration=duration;}
        JSONObject info()throws JSONException{return new JSONObject().put("title",title).put("duration",duration).put("webpage_url",source);}
    }
    private static JSONObject record(Object value,String id,int depth){
        if(depth>64)return null;
        if(value instanceof JSONObject){JSONObject o=(JSONObject)value;if(id.equalsIgnoreCase(o.optString("id"))&&(o.has("audio_url")||o.has("media_urls")))return o;
            Iterator<String> keys=o.keys();while(keys.hasNext()){JSONObject found=record(o.opt(keys.next()),id,depth+1);if(found!=null)return found;}}
        else if(value instanceof JSONArray){JSONArray a=(JSONArray)value;for(int i=0;i<a.length();i++){JSONObject found=record(a.opt(i),id,depth+1);if(found!=null)return found;}}
        return null;
    }
    private static String recordAudio(JSONObject o,String id){
        if(o.optBoolean("drm")||o.optBoolean("is_encrypted"))throw new IllegalArgumentException(UNAVAILABLE);
        if(o.has("status")&&!o.optString("status").equals("complete"))throw new IllegalArgumentException("This Suno song is not ready to download yet.");
        JSONObject config=o.optJSONObject("action_config");JSONArray actions=config==null?null:config.optJSONArray("actions");
        if(actions!=null)for(int i=0;i<actions.length();i++){JSONObject a=actions.optJSONObject(i);if(a!=null&&Arrays.asList("download","download_audio","download_song").contains(a.optString("action_type"))&&(a.optBoolean("disabled")||(a.has("visible")&&!a.optBoolean("visible"))))throw new IllegalArgumentException(UNAVAILABLE);}
        if(!o.optString("audio_url").isEmpty())try{return audioUrl(o.optString("audio_url"),id);}catch(IllegalArgumentException ignored){/* Try only explicit progressive records, never a guessed URL. */}
        JSONArray media=o.optJSONArray("media_urls");if(media!=null)for(int i=0;i<media.length();i++){JSONObject m=media.optJSONObject(i);if(m!=null&&m.optString("delivery").equals("progressive")&&Arrays.asList("","identity","none","plain").contains(m.optString("encoding"))&&!m.optBoolean("drm")&&!m.optBoolean("is_encrypted"))try{return audioUrl(m.optString("url"),id);}catch(IllegalArgumentException ignored){}}
        throw new IllegalArgumentException(UNAVAILABLE);
    }
    private static String entity(String s){return s.replace("&quot;","\"").replace("&#39;","'").replace("&apos;","'").replace("&lt;","<").replace("&gt;",">").replace("&amp;","&");}
    private static String meta(String html,String property){
        Matcher tags=Pattern.compile("<meta\\s+[^>]{0,8192}>",Pattern.CASE_INSENSITIVE).matcher(html);
        Pattern attrs=Pattern.compile("([\\w:-]+)\\s*=\\s*([\"'])(.*?)\\2",Pattern.DOTALL);
        while(tags.find()){Map<String,String> a=new HashMap<>();Matcher m=attrs.matcher(tags.group());while(m.find())a.put(m.group(1).toLowerCase(Locale.ROOT),entity(m.group(3)));if(property.equals(a.get("property")))return a.get("content");}return null;
    }
    static String songId(String html,String page){
        URI p=secure(page);if(p.getPath().matches("/song/"+ID))return p.getPath().substring(6);
        String canonical=meta(html,"og:url");if(canonical!=null){URI u=secure(normalize(canonical));if(u.getPath().matches("/song/"+ID))return u.getPath().substring(6);}
        throw new IllegalArgumentException("This Suno share link did not identify a song. Copy its full song link instead.");
    }
    static Song resolve(String html,String page){
        String id=songId(html,page),source="https://suno.com/song/"+id;List<String> chunks=new ArrayList<>();chunks.add(html);
        String marker="self.__next_f.push(";int pos=0;while((pos=html.indexOf(marker,pos))>=0){pos+=marker.length();try{Object v=new JSONTokener(html.substring(pos)).nextValue();if(v instanceof JSONArray){JSONArray a=(JSONArray)v;for(int i=0;i<a.length();i++)if(a.opt(i) instanceof String)chunks.add(a.getString(i));}}catch(JSONException ignored){}}
        // Parse structured records first so explicit download restrictions cannot be bypassed by og:audio.
        for(String chunk:chunks){List<String> candidates=new ArrayList<>();if(chunk==html){Matcher scripts=Pattern.compile("<script[^>]*>(.*?)</script>",Pattern.DOTALL|Pattern.CASE_INSENSITIVE).matcher(html);while(scripts.find())candidates.add(scripts.group(1));}else candidates.addAll(Arrays.asList(chunk.split("\n")));
            for(String line:candidates){int colon=line.indexOf(':');String[] options=colon>=0?new String[]{line,line.substring(colon+1)}:new String[]{line};for(String text:options){Object value;try{value=new JSONTokener(text).nextValue();}catch(JSONException e){continue;}JSONObject r=record(value,id,0);if(r!=null){String title=r.optString("title",meta(html,"og:title"));JSONObject md=r.optJSONObject("metadata");return new Song(recordAudio(r,id),title==null?"Suno "+id:title,source,md==null?0:md.optDouble("duration",0));}}}}
        String audio=meta(html,"og:audio"),title=meta(html,"og:title");if(audio!=null)return new Song(audioUrl(audio,id),title==null?"Suno "+id:title,source,0);
        throw new IllegalArgumentException(UNAVAILABLE);
    }
    interface Progress {void update(String value);}
    private final OkHttpClient client;
    SunoImport(){this(new OkHttpClient.Builder().followRedirects(false).followSslRedirects(false).connectTimeout(10,TimeUnit.SECONDS).readTimeout(10,TimeUnit.SECONDS).callTimeout(120,TimeUnit.SECONDS).build());}
    SunoImport(OkHttpClient client){this.client=client;}
    private volatile Call active;private volatile boolean cancelled;
    void cancel(){cancelled=true;Call call=active;if(call!=null)call.cancel();}
    private void check()throws IOException{if(cancelled)throw new IOException("Download cancelled.");}
    private Response get(String target)throws IOException{check();Call call=client.newCall(new Request.Builder().url(target).header("User-Agent","AMPVerse/1.1").build());active=call;if(cancelled)call.cancel();return call.execute();}
    Song inspect(String input)throws Exception{
        String target=normalize(input);URI direct=URI.create(target);if(audioHost(direct.getHost()))return new Song(target,"Suno "+audioId(direct),"https://suno.com/song/"+audioId(direct),0);
        for(int n=0;n<6;n++)try(Response r=get(target)){
            if(r.isRedirect()){String location=r.header("Location");if(location==null)throw new IOException(UNAVAILABLE);target=normalize(URI.create(target).resolve(location).toString());continue;}
            if(!r.isSuccessful()||r.body()==null)throw new IOException(UNAVAILABLE);
            ByteArrayOutputStream out=new ByteArrayOutputStream();copy(r.body(),out,4*1024*1024,null);String html=out.toString(StandardCharsets.UTF_8.name());
            if(URI.create(target).getPath().startsWith("/s/")){target="https://suno.com/song/"+songId(html,target);continue;}
            return resolve(html,target);
        }throw new IOException("The Suno link redirected too many times.");
    }
    void download(Song song,File target,Progress progress)throws Exception{
        String url=song.audio,id=URI.create(song.source).getPath().substring(6);
        for(int n=0;n<6;n++)try(Response r=get(audioUrl(url,id))){
            if(r.isRedirect()){String location=r.header("Location");if(location==null)throw new IOException(UNAVAILABLE);url=audioUrl(URI.create(url).resolve(location).toString(),id);continue;}
            if(!r.isSuccessful()||r.body()==null)throw new IOException(UNAVAILABLE);
            try(OutputStream out=new FileOutputStream(target)){copy(r.body(),out,256L*1024*1024,progress);}if(target.length()==0)throw new IOException("Suno returned an empty audio file.");return;
        }throw new IOException("Suno audio redirected too many times.");
    }
    private void copy(ResponseBody body,OutputStream out,long limit,Progress progress)throws IOException{
        if(body.contentLength()>limit)throw new IOException("Suno response exceeds the import size limit.");long count=0,last=0;byte[] buffer=new byte[65536];try(InputStream in=body.byteStream()){int n;while((n=in.read(buffer))!=-1){check();count+=n;if(count>limit)throw new IOException("Suno response exceeds the import size limit.");out.write(buffer,0,n);if(progress!=null&&count-last>=1024*1024){progress.update("Downloading Suno audio… "+count/(1024*1024)+" MB");last=count;}}}check();
    }
}
