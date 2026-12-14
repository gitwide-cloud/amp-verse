package cloud.gitwide.ampverse;
import android.content.*;
import androidx.media3.common.MediaItem;
import org.json.*;
import java.util.*;
/** Ordered imported positions are separate from playable IDs; no audio/tag writes. */
final class PhoneSourcePlaylists {
 static final String FIELD="_amp_phone_import";
 static String text(String s){return s==null?"":s;}
 static String key(String value){StringBuilder out=new StringBuilder();for(int c:value.toLowerCase(Locale.ROOT).codePoints().toArray()){if(c=='('||c=='[')out.append(" ( ");else if(c==')'||c==']')out.append(" ) ");else out.appendCodePoint(Character.isLetterOrDigit(c)?c:' ');}return out.toString().trim().replaceAll("\\s+"," ");}
 static String qualified(String title,String version){if(version.trim().isEmpty())return title;String wanted=key(version);StringBuilder group=new StringBuilder();char opening=0;for(char c:title.toCharArray()){if(c=='('||c=='['){group.setLength(0);opening=c;}else if(c==')'||c==']'){if(((opening=='('&&c==')')||(opening=='['&&c==']'))&&key(group.toString()).equals(wanted))return title;opening=0;}else if(opening!=0)group.append(c);}return title+" ("+version+")";}
 static String[] names(MediaItem item){String artist=text(item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString()),title=text(item.mediaMetadata.title==null?"":item.mediaMetadata.title.toString());if(artist.equalsIgnoreCase("Local audio"))artist="";if(artist.isEmpty()&&title.contains(" - ")){String[] parts=title.split(" - ",2);artist=parts[0];title=parts[1].replaceFirst("(?i)\\.(mp3|m4a|flac|wav|opus|ogg)$","");}String version=DjEngine.preparation(item).optString("version");return new String[]{artist,qualified(title,version)};}
 static boolean validId(String id){return !id.isEmpty()&&id.length()<=128&&id.chars().noneMatch(Character::isISOControl);}
 static boolean validUrl(String link){try{if(link.isEmpty())return true;java.net.URI uri=new java.net.URI(link);return link.length()<=2048&&(uri.getScheme().equals("https")||uri.getScheme().equals("http"))&&uri.getHost()!=null&&uri.getUserInfo()==null;}catch(Exception e){return false;}}
 static void validate(JSONObject metadata)throws Exception {if(!validUrl(metadata.optString("source"))||(!metadata.optString("import_id").isEmpty()&&!validId(metadata.optString("import_id"))))throw new IllegalArgumentException("Invalid playlist identity or source link");if(metadata.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8).length>250000)throw new IllegalArgumentException("Playlist details are too large");JSONArray rows=metadata.getJSONArray("items");if(rows.length()==0||rows.length()>1000)throw new IllegalArgumentException("Choose a playlist with 1–1000 songs");Set<String> ids=new HashSet<>();for(int n=0;n<rows.length();n++){JSONObject row=rows.getJSONObject(n);String id=row.optString("id",Integer.toString(n));if(!validId(id)||!validUrl(row.optString("url"))||!ids.add(id)||row.optString("title").trim().isEmpty()||row.optString("title").length()>2000||row.optString("artist").length()>1000||row.optString("version").length()>1000)throw new IllegalArgumentException("Invalid playlist song details");}}
 static JSONArray preview(JSONObject metadata,List<MediaItem> library)throws Exception {
  validate(metadata);Map<String,Set<String>> index=new HashMap<>();for(MediaItem song:library){String[] names=names(song);index.computeIfAbsent(key(names[0])+"\n"+key(names[1]),v->new LinkedHashSet<>()).add(song.mediaId);}
  JSONArray rows=new JSONArray();JSONArray requested=metadata.getJSONArray("items");for(int n=0;n<requested.length();n++){JSONObject row=new JSONObject(requested.getJSONObject(n).toString());row.put("id",row.optString("id",Integer.toString(n)));String artist=row.optString("artist");Set<String> matches=index.get(key(artist)+"\n"+key(qualified(row.getString("title"),row.optString("version"))));row.remove("media_id");if(!artist.trim().isEmpty()&&matches!=null&&matches.size()==1)row.put("media_id",matches.iterator().next());rows.put(row);}return rows;
 }
 static JSONArray songs(JSONArray rows)throws Exception {JSONArray result=new JSONArray();for(int n=0;n<rows.length();n++){String id=rows.getJSONObject(n).optString("media_id");if(!id.isEmpty())result.put(id);}return result;}
 static JSONObject create(Context c,JSONObject metadata,String name,String libraryBaseline)throws Exception {
  if(name.trim().isEmpty()||name.length()>180)throw new IllegalArgumentException("Enter a playlist name (1–180 characters)");
  synchronized(LibraryStore.class){synchronized(PhonePlaylists.class){LibraryStore.Snapshot snapshot=LibraryStore.snapshot(c);if(!Objects.equals(libraryBaseline,stamp(snapshot)))throw new IllegalStateException("Library changed. Read the playlist matches again before saving.");
   JSONArray rows=preview(metadata,snapshot.items);String importId=metadata.optString("import_id");if(importId.isEmpty())importId=UUID.randomUUID().toString();JSONArray prior=PhonePlaylists.local(c);for(int i=0;i<prior.length();i++){JSONObject saved=prior.getJSONObject(i).optJSONObject(FIELD);if(saved!=null&&saved.optString("id").equals(importId))throw new IllegalStateException("This import is already saved. Open its Library playlist or To find list.");}
   JSONObject source=new JSONObject().put("version",1).put("id",importId).put("url",metadata.optString("source")).put("auto_fill",true).put("entries",rows);
   JSONObject list=new JSONObject().put("id","import-"+UUID.randomUUID()).put("name",name.trim()).put("smart",false).put("songs",songs(rows)).put(FIELD,source);
   PhonePlaylists.save(c,list);changed(c);return list;
  }}
 }
 static String stamp(LibraryStore.Snapshot snapshot){return snapshot.sourceImportStamp();}
 static void changed(Context c){c.getContentResolver().notifyChange(PlaylistImportsProvider.URI,null);LibraryNamesProvider.changed(c);}
 static void fill(Context c,String importId,String rowId,MediaItem item)throws Exception {
  synchronized(PhonePlaylists.class){JSONArray lists=PhonePlaylists.local(c);boolean found=false;
   for(int n=0;n<lists.length();n++){JSONObject list=lists.getJSONObject(n),source=list.optJSONObject(FIELD);if(source==null||!source.optString("id").equals(importId))continue;found=true;
    if(!source.optBoolean("auto_fill")||!list.optJSONArray("songs").toString().equals(songs(source.getJSONArray("entries")).toString()))throw new IllegalStateException("You edited this playlist. Automatic filling is paused; choose a song in Library to review it.");
    JSONArray rows=source.getJSONArray("entries");boolean rowFound=false;for(int i=0;i<rows.length();i++){JSONObject row=rows.getJSONObject(i);if(!row.optString("id").equals(rowId))continue;rowFound=true;String prior=row.optString("media_id");if(!prior.isEmpty()&&!prior.equals(item.mediaId))throw new IllegalStateException("This playlist position is already filled");row.put("media_id",item.mediaId);}
    if(!rowFound)throw new IllegalStateException("The requested playlist position no longer exists");list.put("songs",songs(rows));PhonePlaylists.save(c,list);
   }if(!found)throw new IllegalStateException("Save the imported playlist in Library before filling its missing songs");changed(c);
  }
 }
 static void reconcile(Context c)throws Exception {
  synchronized(LibraryStore.class){synchronized(PhonePlaylists.class){JSONArray lists=PhonePlaylists.local(c);List<MediaItem> library=LibraryStore.read(c);boolean changed=false;
   for(int n=0;n<lists.length();n++){JSONObject list=lists.getJSONObject(n),source=list.optJSONObject(FIELD);if(source==null||!source.optBoolean("auto_fill"))continue;JSONArray old=source.getJSONArray("entries");if(!list.getJSONArray("songs").toString().equals(songs(old).toString())){source.put("auto_fill",false);PhonePlaylists.save(c,list);changed=true;continue;}
    JSONObject wanted=new JSONObject().put("items",old);JSONArray fresh=preview(wanted,library);boolean updated=false;for(int i=0;i<old.length();i++)if(old.getJSONObject(i).optString("media_id").isEmpty()&&!fresh.getJSONObject(i).optString("media_id").isEmpty()){old.getJSONObject(i).put("media_id",fresh.getJSONObject(i).getString("media_id"));updated=true;}
    if(updated){list.put("songs",songs(old));PhonePlaylists.save(c,list);changed=true;}
   }if(changed)changed(c);
  }}
 }
 static void show(android.app.Activity a,JSONObject list){try{JSONObject source=list.getJSONObject(FIELD);JSONArray rows=source.getJSONArray("entries");String[] labels=new String[rows.length()];for(int n=0;n<rows.length();n++){JSONObject row=rows.getJSONObject(n);labels[n]=(n+1)+". "+row.optString("artist")+" - "+qualified(row.getString("title"),row.optString("version"))+" · "+(row.optString("media_id").isEmpty()?"Missing — position kept":"In Library");}new android.app.AlertDialog.Builder(a).setTitle("Imported playlist positions").setItems(labels,null).setPositiveButton("Close",null).show();}catch(Exception e){android.widget.Toast.makeText(a,e.getMessage(),android.widget.Toast.LENGTH_LONG).show();}}
}
