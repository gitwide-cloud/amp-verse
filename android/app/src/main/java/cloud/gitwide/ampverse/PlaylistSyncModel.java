package cloud.gitwide.ampverse;

import java.util.*;
import org.json.*;

/** Durable playlist and library settings state. No Android, playback, analysis, or network ownership. */
final class PlaylistSyncModel {
    private static final int MAX_SMART_DOCUMENT_VERSION=5;
    static String trackKey(String path)throws JSONException {try{byte[] d=java.security.MessageDigest.getInstance("SHA-256").digest(path.getBytes(java.nio.charset.StandardCharsets.UTF_8));return String.format(java.util.Locale.ROOT,"song_%064x",new java.math.BigInteger(1,d));}catch(java.security.GeneralSecurityException e){throw new JSONException("SHA256 unavailable");}}
    static JSONObject copy(JSONObject value)throws JSONException{return new JSONObject(value.toString());}
    static JSONObject state(String server,String library,String device)throws JSONException{return new JSONObject().put("version",1).put("server_id",server).put("library_id",library).put("device_id",device).put("documents",new JSONObject()).put("mappings",new JSONObject()).put("catalog",new JSONObject());}
    static boolean equal(Object a,Object b)throws JSONException {
        if(a==null||a==JSONObject.NULL)return b==null||b==JSONObject.NULL;
        if(a instanceof JSONObject&&b instanceof JSONObject){JSONObject x=(JSONObject)a,y=(JSONObject)b;if(x.length()!=y.length())return false;Iterator<String> keys=x.keys();while(keys.hasNext()){String k=keys.next();if(!y.has(k)||!equal(x.get(k),y.get(k)))return false;}return true;}
        if(a instanceof JSONArray&&b instanceof JSONArray){JSONArray x=(JSONArray)a,y=(JSONArray)b;if(x.length()!=y.length())return false;for(int i=0;i<x.length();i++)if(!equal(x.get(i),y.get(i)))return false;return true;}
        if(a instanceof Number&&b instanceof Number)return new java.math.BigDecimal(a.toString()).compareTo(new java.math.BigDecimal(b.toString()))==0;
        return a.equals(b);
    }
    static void authority(JSONObject state,JSONObject message)throws JSONException {
        if(!state.getString("server_id").equals(message.getString("server_id"))||!state.getString("library_id").equals(message.getString("library_id")))throw new JSONException("Selected server/library changed; synchronization paused");
    }
    static void pull(JSONObject state,JSONObject snapshot)throws JSONException {
        authority(state,snapshot);if(snapshot.getInt("protocol")!=1)throw new JSONException("Unsupported playlist sync protocol");
        double playbackTarget=LoudnessTarget.envelope(snapshot);
        JSONArray roster=snapshot.optJSONArray("paired_devices");
        if(roster!=null&&roster.length()>500)throw new JSONException("Too many paired devices");
        state.put("paired_devices",roster==null?new JSONArray():new JSONArray(roster.toString()));
        JSONArray docs=snapshot.getJSONArray("documents");if(docs.length()>1000)throw new JSONException("Too many server playlists");
        JSONObject entries=state.getJSONObject("documents");
        Set<String> listed=new HashSet<>();
        int containerVersion=snapshot.optInt("smart_document_version",1);
        boolean hasSmartDocument=false;
        for(int i=0;i<docs.length();i++){JSONObject canonical=copy(docs.getJSONObject(i));String id=canonical.getString("document_id");String kind=canonical.getString("kind");
            listed.add(id);
            if(!(kind.equals("normal")&&id.startsWith("normal_")||kind.equals("smart")&&id.startsWith("smart_")))throw new JSONException("Unsupported playlist document");
            int version=canonical.optInt("document_version",-1);
            if(kind.equals("smart")){hasSmartDocument=true;containerVersion=Math.max(containerVersion,version);}
            if(version<1||version>MAX_SMART_DOCUMENT_VERSION||kind.equals("normal")&&version!=1)throw new JSONException("Update AMP Verse to use this playlist format; saved drafts were kept");
            if(kind.equals("normal")){JSONArray refs=canonical.getJSONObject("document").getJSONArray("tracks");if(refs.length()>20000)throw new JSONException("Too many ordered references");for(int n=0;n<refs.length();n++){JSONObject ref=refs.getJSONObject(n);String path=ref.getString("relative_path");if(!state.getString("library_id").equals(ref.getString("library_id"))||path.isEmpty()||path.startsWith("/")||path.contains("\\")||path.contains(":")||Arrays.asList(path.split("/",-1)).contains("..")||Arrays.asList(path.split("/",-1)).contains("")||!trackKey(path).equals(ref.getString("track_key")))throw new JSONException("Server track reference identity is invalid");JSONObject known=copy(ref).put("title",path);if(!state.getJSONObject("catalog").has(ref.getString("track_key")))state.getJSONObject("catalog").put(ref.getString("track_key"),known);}}
            JSONObject entry=entries.optJSONObject(id);if(entry==null){entry=new JSONObject();entries.put(id,entry);}
            JSONObject prior=entry.optJSONObject("current");
            if(prior==null||!equal(prior.opt("revision"),canonical.opt("revision")))
                entry.put("current_received_ms",System.currentTimeMillis());
            entry.remove("hidden_by_server");entry.put("current",canonical);
            rebaseUnsentEdit(state,entry,canonical);
            if(!entry.has("desired")&&!entry.has("pending")&&!entry.has("blocked"))entry.put("baseline",canonical);
        }
        // Server deletes: drop untouched copies; keep a phone copy that has unsent edits.
        JSONArray gone=snapshot.optJSONArray("deleted");
        if(gone!=null)for(int i=0;i<gone.length()&&i<1000;i++){
            String id=gone.getJSONObject(i).optString("document_id");JSONObject entry=entries.optJSONObject(id);
            if(entry==null||entry.has("pending"))continue;
            if(entry.optBoolean("delete")||!entry.has("desired")){entries.remove(id);removed(state).put(id);}
            else if(!entry.has("blocked"))entry.put("blocked",new JSONObject().put("status","deleted_on_server")).put("blocked_message","Deleted on the server, but changed on this phone. Your copy is kept.");
        }
        // Keep cached files and edits when visibility changes, but remove a
        // foreign playlist from browsing as soon as a capable server omits it.
        if(snapshot.optBoolean("playlist_visibility")){
            Iterator<String> ids=entries.keys();
            while(ids.hasNext()){
                String id=ids.next();JSONObject entry=entries.getJSONObject(id),current=entry.optJSONObject("current");
                if(current!=null&&!listed.contains(id)&&!state.getString("device_id").equals(current.optString("owner_device")))
                    entry.put("hidden_by_server",true);
            }
        }
        JSONArray locked=snapshot.optJSONArray("locked_playlists"),names=new JSONArray();
        if(locked!=null){
            if(locked.length()>1000)throw new JSONException("Too many shared playlists");
            for(int i=0;i<locked.length();i++){
                JSONObject row=locked.getJSONObject(i);String id=row.optString("document_id"),name=row.optString("name"),owner=row.optString("owner_device","");
                if(!row.optBoolean("locked")||listed.contains(id)||id.isEmpty()||name.trim().isEmpty()||row.isNull("owner_device")||owner.isEmpty())continue;
                names.put(new JSONObject().put("document_id",id).put("name",name)
                    .put("owner_device",owner).put("owner_name",row.optString("owner_name")));
            }
        }
        state.put("locked_playlists",names);
        // An empty older snapshot may represent a v2 container, but an actual
        // v1 Smart document is evidence of its true container version.
        if(!hasSmartDocument&&!snapshot.has("smart_document_version"))containerVersion=2;
        if(containerVersion<1||containerVersion>MAX_SMART_DOCUMENT_VERSION)throw new JSONException("Update AMP Verse to use these server Smart Playlists");
        state.put("smart_document_version",containerVersion);
        int supported=snapshot.optInt("max_smart_document_version",2);
        state.put("max_smart_document_version",supported);
        Iterator<String> retainedIds=entries.keys();
        while(retainedIds.hasNext()) {
            JSONObject entry=entries.getJSONObject(retainedIds.next());
            JSONObject blocked=entry.optJSONObject("blocked"),desired=entry.optJSONObject("desired");
            if(blocked!=null&&"server_update_required".equals(blocked.optString("status"))&&desired!=null&&desired.optInt("document_version",1)<=supported) {
                entry.remove("blocked");entry.remove("blocked_message");
            }
        }
        state.put("playback",new JSONObject().put("version",1).put("target_lufs",playbackTarget));
        state.put("smart_revision",snapshot.opt("smart_revision")).put("snapshot_token",snapshot.optString("snapshot_token"));
        state.put("playlist_visibility",snapshot.optBoolean("playlist_visibility"));
        state.put("playlist_access",snapshot.optBoolean("playlist_access"));
    }
    static JSONArray removed(JSONObject state)throws JSONException{JSONArray out=state.optJSONArray("removed_documents");if(out==null){out=new JSONArray();state.put("removed_documents",out);}return out;}
    /** Asks the server to delete a synced playlist everywhere. Songs stay in the library. */
    static void requestDelete(JSONObject state,String id)throws JSONException {
        JSONObject entry=state.getJSONObject("documents").optJSONObject(id);
        if(entry==null||!entry.has("current"))throw new JSONException("This playlist is not on the server");
        if(entry.has("pending"))throw new JSONException("Wait for this playlist to finish syncing, then try again");
        entry.put("delete",true);entry.remove("desired");entry.remove("desired_base_document");entry.remove("blocked");entry.remove("blocked_message");entry.remove("other_local_draft");
    }
    private static JSONObject deleteOperation(JSONObject state,JSONObject current,String operationId)throws JSONException {
        boolean smart=current.getString("kind").equals("smart");Object base=smart&&state.opt("smart_revision") instanceof JSONObject?state.get("smart_revision"):current.opt("revision");
        return new JSONObject().put("protocol",1).put("operation_id",operationId).put("device_id",state.getString("device_id")).put("server_id",state.getString("server_id")).put("library_id",state.getString("library_id")).put("document_id",current.getString("document_id")).put("kind",current.getString("kind")).put("document_version",current.optInt("document_version",1)).put("action","delete").put("base_revision",base==null?JSONObject.NULL:base).put("document",JSONObject.NULL);
    }
    static String deliveryStatus(JSONObject state)throws JSONException {
        int queued=0,blocked=0;JSONObject entries=state.getJSONObject("documents");Iterator<String> ids=entries.keys();
        while(ids.hasNext()){JSONObject entry=entries.getJSONObject(ids.next());if(entry.has("blocked"))blocked++;else if(entry.has("desired")||entry.has("pending"))queued++;}
        if(blocked>0)return blocked+" saved phone draft(s) need review; they have NOT been delivered. "+queued+" edit(s) still queued.";
        if(queued>0)return queued+" saved phone edit(s) queued; waiting for server acknowledgment.";
        return "Server saved playlists verified. Other devices receive updates when connected; phone-only drafts are not uploaded.";
    }
    static JSONObject visible(JSONObject entry)throws JSONException {return copy(entry.has("desired")?entry.getJSONObject("desired"):entry.getJSONObject("baseline"));}
    private static void rebaseUnsentEdit(JSONObject state,JSONObject entry,JSONObject canonical)throws JSONException {
        JSONObject desired=entry.optJSONObject("desired");
        if(desired==null||desired.optBoolean("new_document")||entry.has("pending")||entry.has("blocked")
            ||equal(desired.opt("revision"),canonical.opt("revision")))return;
        JSONObject base=entry.optJSONObject("desired_base_document");
        JSONObject current=canonical.getJSONObject("document"),proposed=desired.getJSONObject("document");
        if(base==null)return;
        JSONArray baseTracks=base.optJSONArray("tracks"),currentTracks=current.optJSONArray("tracks"),
            proposedTracks=proposed.optJSONArray("tracks");
        if(baseTracks==null||currentTracks==null||proposedTracks==null||currentTracks.length()<=baseTracks.length()
            ||proposedTracks.length()<=baseTracks.length())return;
        JSONObject merged,rebased;
        try{
            merged=mergeDraft(base,current,proposed);
            rebased=copy(desired).put("document",merged).put("revision",canonical.get("revision"))
                .put("document_version",Math.max(desired.getInt("document_version"),canonical.getInt("document_version")));
            wireBound(operation(state,rebased,"00000000-0000-0000-0000-000000000000"));
        }catch(JSONException conflict){
            entry.put("blocked",new JSONObject().put("status","overlapping_edit"))
                .put("blocked_message","This playlist changed in two places. Review both versions.");
            return;
        }
        entry.put("baseline",canonical);
        if(equal(merged,current)){
            entry.remove("desired");entry.remove("desired_base_document");
        }else{
            entry.put("desired",rebased).put("desired_base_document",copy(current));
        }
    }
    private static JSONObject mergeDraft(JSONObject base,JSONObject current,JSONObject proposed)throws JSONException {
        JSONObject merged=copy(current);Set<String> keys=new HashSet<>();Iterator<String> a=base.keys(),b=proposed.keys();while(a.hasNext())keys.add(a.next());while(b.hasNext())keys.add(b.next());
        for(String key:keys){
            if(equal(base.opt(key),proposed.opt(key)))continue;
            if(!equal(current.opt(key),base.opt(key))&&!equal(current.opt(key),proposed.opt(key))){
                JSONArray appended="tracks".equals(key)?mergeAppendedTracks(base,current,proposed):null;
                if(appended==null)throw new JSONException("Both drafts changed "+key);
                merged.put(key,appended);
            }else if(proposed.has(key))merged.put(key,proposed.get(key));else merged.remove(key);
        }
        return merged;
    }
    private static JSONArray mergeAppendedTracks(JSONObject base,JSONObject current,JSONObject proposed)throws JSONException {
        JSONArray original=base.optJSONArray("tracks"),theirs=current.optJSONArray("tracks"),mine=proposed.optJSONArray("tracks");
        if(original==null||theirs==null||mine==null||theirs.length()<original.length()||mine.length()<original.length())
            return null;
        int prefix=original.length();
        if((long)theirs.length()+mine.length()-prefix>20000)return null;
        for(int i=0;i<prefix;i++){
            if(!equal(original.get(i),theirs.get(i))||!equal(original.get(i),mine.get(i)))return null;
        }
        Set<String> added=new HashSet<>();
        for(int i=prefix;i<theirs.length();i++)added.add(theirs.getJSONObject(i).getString("track_key"));
        JSONArray merged=new JSONArray(theirs.toString());
        for(int i=prefix;i<mine.length();i++){
            JSONObject song=mine.getJSONObject(i);
            if(added.contains(song.getString("track_key")))return null;
            merged.put(song);
        }
        return merged;
    }
    private static JSONObject operation(JSONObject state,JSONObject desired,String operationId)throws JSONException {
        Object baseline=desired.opt("revision");boolean creating=desired.optBoolean("new_document");
        JSONObject operation=new JSONObject().put("protocol",1).put("operation_id",operationId).put("device_id",state.getString("device_id")).put("server_id",state.getString("server_id")).put("library_id",state.getString("library_id")).put("document_id",desired.getString("document_id")).put("kind",desired.getString("kind")).put("document_version",desired.getInt("document_version")).put("action",creating?"create":"update").put("base_revision",baseline==null?JSONObject.NULL:baseline).put("document",copy(desired.getJSONObject("document")));
        if(creating&&desired.has("creation_visibility"))operation.put("creation_visibility",desired.getString("creation_visibility"));
        return operation;
    }
    private static void wireBound(JSONObject operation)throws JSONException {if(operation.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8).length>1024*1024)throw new JSONException("This edit exceeds the server operation limit; reduce it before saving");}
    private static int draftVersion(JSONObject state,JSONObject entry,JSONObject document) {
        int floor=state.optInt("smart_document_version",2);
        JSONObject current=entry.optJSONObject("current");
        if(current!=null&&"smart".equals(current.optString("kind")))floor=Math.max(floor,current.optInt("document_version",1));
        return Math.max(floor,PhoneSmartRules.requiredVersion(document));
    }
    static void save(JSONObject state,JSONObject original,JSONObject document)throws JSONException {
        String name=document.optString("name");if(name.trim().isEmpty()||name.getBytes(java.nio.charset.StandardCharsets.UTF_8).length>200)throw new JSONException("Playlist names must be 1–200 UTF-8 bytes");
        if(original.getString("kind").equals("normal")&&document.getJSONArray("tracks").length()>20000)throw new JSONException("Too many playlist references");
        if(!original.optBoolean("new_document")&&equal(original.getJSONObject("document"),document))return;
        wireBound(operation(state,copy(original).put("document",copy(document)),"00000000-0000-0000-0000-000000000000"));
        String id=original.getString("document_id");JSONObject entries=state.getJSONObject("documents"),entry=entries.optJSONObject(id);
        if(entry==null){entry=new JSONObject();entries.put(id,entry);}
        JSONObject desired=copy(original);desired.put("document",copy(document));
        if(entry.has("desired")){
            JSONObject previous=entry.getJSONObject("desired");
            try{if(!equal(previous.opt("revision"),original.opt("revision")))throw new JSONException("The editor baseline changed");desired=copy(previous);desired.put("document",mergeDraft(original.getJSONObject("document"),previous.getJSONObject("document"),document));}
            catch(JSONException conflict){entry.put("other_local_draft",copy(previous)).put("blocked",new JSONObject().put("status","local_draft_conflict")).put("blocked_message","Overlapping saved phone drafts require review");entry.put("desired_base_document",copy(original.getJSONObject("document")));entry.put("desired",copy(original).put("document",copy(document)));return;}
        }else entry.put("desired_base_document",copy(original.getJSONObject("document")));
        if(desired.getString("kind").equals("smart"))desired.put("document_version",draftVersion(state,entry,desired.getJSONObject("document")));
        entry.put("desired",desired);
        JSONObject blocked=entry.optJSONObject("blocked");
        if(blocked!=null&&"server_update_required".equals(blocked.optString("status"))&&desired.optInt("document_version",1)<=state.optInt("max_smart_document_version",2)) {
            entry.remove("blocked");entry.remove("blocked_message");
        }
    }
    static JSONObject next(JSONObject state)throws JSONException {
        JSONObject entries=state.getJSONObject("documents");List<String> ids=new ArrayList<>();Iterator<String> it=entries.keys();while(it.hasNext())ids.add(it.next());Collections.sort(ids);
        for(String id:ids){JSONObject entry=entries.getJSONObject(id);if(entry.has("blocked")||entry.optBoolean("hidden_by_server"))continue;
            if(entry.has("pending")){
                JSONObject pending=entry.getJSONObject("pending");
                if(pending.has("creation_visibility")&&!state.optBoolean("playlist_visibility"))continue;
                return copy(pending);
            }
            if(entry.optBoolean("delete")){JSONObject op=deleteOperation(state,entry.getJSONObject("current"),UUID.randomUUID().toString());entry.put("pending",op);return copy(op);}
            if(!entry.has("desired"))continue;
            JSONObject desired=entry.getJSONObject("desired");
            if(desired.optBoolean("new_document")&&desired.has("creation_visibility")&&!state.optBoolean("playlist_visibility"))continue;
            if(desired.getString("kind").equals("smart"))desired.put("document_version",draftVersion(state,entry,desired.getJSONObject("document")));
            if(desired.getString("kind").equals("smart")&&desired.optInt("document_version",1)>state.optInt("max_smart_document_version",2)) {
                entry.put("blocked",new JSONObject().put("status","server_update_required"));
                entry.put("blocked_message","Update the selected server to sync these Smart Playlist filters. Your phone draft is kept.");
                continue;
            }
            JSONObject op=operation(state,desired,UUID.randomUUID().toString());wireBound(op);
            entry.put("pending",op);return copy(op);
        }return null;
    }
    static void reply(JSONObject state,JSONObject operation,int status,JSONObject response)throws JSONException {
        JSONObject entry=state.getJSONObject("documents").getJSONObject(operation.getString("document_id"));
        if(!entry.has("pending")||!entry.getJSONObject("pending").getString("operation_id").equals(operation.getString("operation_id")))throw new JSONException("Operation acknowledgment did not match pending request");
        if("delete".equals(operation.optString("action"))&&status==200&&response.optString("status").equals("applied")){
            authority(state,response);if(!response.getString("operation_id").equals(operation.getString("operation_id")))throw new JSONException("Wrong operation acknowledgment");
            JSONObject canonical=response.getJSONObject("canonical");
            if(!canonical.optBoolean("deleted")||!canonical.optString("document_id").equals(operation.getString("document_id")))throw new JSONException("Delete acknowledgment is invalid");
            state.getJSONObject("documents").remove(operation.getString("document_id"));removed(state).put(operation.getString("document_id"));
            if(operation.getString("kind").equals("smart")&&canonical.opt("revision") instanceof JSONObject&&equal(state.opt("smart_revision"),operation.opt("base_revision")))state.put("smart_revision",canonical.get("revision"));
            return;
        }
        if(status==403&&"playlist_not_yours".equals(response.optString("code"))){entry.remove("pending");entry.remove("delete");entry.put("blocked",copy(response)).put("blocked_message",response.optString("error","Only the device that made this playlist can change it."));return;}
        if(status==200&&response.optString("status").equals("applied")){
            authority(state,response);if(!response.getString("operation_id").equals(operation.getString("operation_id")))throw new JSONException("Wrong operation acknowledgment");
            JSONObject canonical=copy(response.getJSONObject("canonical"));
            JSONObject revision=canonical.optJSONObject("revision");
            Object ordinal=revision==null?null:revision.opt("revision");
            Object schema=canonical.opt("document_version");int version=canonical.optInt("document_version",-1),requested=operation.getInt("document_version");
            if(!(schema instanceof Number)||!schema.toString().matches("[0-9]+")||!canonical.optString("kind").equals(operation.getString("kind"))||version<requested||version>5
                ||operation.getString("kind").equals("normal")&&version!=1
                ||revision==null||!(ordinal instanceof Number)||!ordinal.toString().matches("[0-9]+")
                ||!state.getString("library_id").equals(revision.optString("library_id")))
                throw new JSONException("Canonical acknowledgment shape or library revision is invalid");
            if(!canonical.getString("document_id").equals(operation.getString("document_id"))||!equal(canonical.getJSONObject("document"),operation.getJSONObject("document")))throw new JSONException("Acknowledgment document differs from saved proposal");
            if(operation.has("creation_visibility")&&!operation.getString("creation_visibility").equals(canonical.optString("visibility")))
                throw new JSONException("The server did not confirm this playlist's visibility");
            entry.put("baseline",canonical).put("current",canonical);entry.remove("pending");
            JSONObject desired=entry.optJSONObject("desired");
            if(desired!=null&&!entry.has("blocked")){if(equal(desired.getJSONObject("document"),operation.getJSONObject("document"))){entry.remove("desired");entry.remove("desired_base_document");}else {
                JSONObject base=entry.getJSONObject("desired_base_document"),proposed=desired.getJSONObject("document"),merged=copy(canonical.getJSONObject("document"));Set<String> keys=new HashSet<>();Iterator<String> a=base.keys(),b=proposed.keys();while(a.hasNext())keys.add(a.next());while(b.hasNext())keys.add(b.next());for(String key:keys)if(!equal(base.opt(key),proposed.opt(key))){if(proposed.has(key))merged.put(key,proposed.get(key));else merged.remove(key);}
                desired.put("document",merged).put("revision",canonical.get("revision"));desired.remove("new_document");entry.put("desired_base_document",copy(canonical.getJSONObject("document")));
            }}
            if(operation.getString("kind").equals("smart")){
                Object oldRevision=operation.opt("base_revision"),newRevision=canonical.get("revision");if(equal(state.opt("smart_revision"),oldRevision))state.put("smart_revision",newRevision);
                JSONObject entries=state.getJSONObject("documents");Iterator<String> ids=entries.keys();while(ids.hasNext()){String id=ids.next();if(id.equals(operation.getString("document_id")))continue;JSONObject other=entries.getJSONObject(id);for(String slot:new String[]{"baseline","current","desired"}){JSONObject value=other.optJSONObject(slot);if(value!=null&&value.optString("kind").equals("smart")&&equal(value.opt("revision"),oldRevision)&&!other.has("blocked")&&!other.has("pending"))value.put("revision",newRevision).put("document_version",canonical.getInt("document_version"));}}
            }
        }else if(status==409||status==400){if(entry.optBoolean("delete")){entry.remove("pending");entry.remove("delete");entry.put("blocked_message","The playlist changed on the server, so it was not deleted. Try again.");return;}entry.put("blocked",copy(response)).put("blocked_message",status==409?"Conflict / uncertain receipt. Your phone edit is retained.":"Server rejected this playlist. Your phone edit is retained.");}
        // Transport/5xx: the same persisted pending operation ID is retried; never issue a replacement.
    }
    static void useServer(JSONObject state,String id,JSONObject reviewed)throws JSONException {
        JSONObject entry=state.getJSONObject("documents").getJSONObject(id);if(!equal(entry.opt("current"),reviewed))throw new JSONException("The server version changed since review; reopen the review.");if(!entry.has("current"))throw new JSONException("Refresh the server version first");
        entry.put("baseline",copy(entry.getJSONObject("current")));entry.remove("desired");entry.remove("desired_base_document");entry.remove("other_local_draft");entry.remove("pending");entry.remove("blocked");entry.remove("blocked_message");
    }
    static void reviewKeepDraft(JSONObject state,String id,JSONObject reviewed)throws JSONException {
        reviewKeepDraft(state,id,reviewed,false);
    }
    private static void reviewKeepDraft(JSONObject state,String id,JSONObject reviewed,boolean preferPhone)throws JSONException {
        JSONObject entry=state.getJSONObject("documents").getJSONObject(id);if(!equal(entry.opt("current"),reviewed))throw new JSONException("The server version changed since review; reopen the review.");if(!entry.has("current")||!entry.has("desired"))throw new JSONException("Both server version and phone draft are required");
        // Called only after explicit review. New operation uses the freshly reviewed canonical revision.
        JSONObject base=entry.getJSONObject("desired_base_document"),proposed=entry.getJSONObject("desired").getJSONObject("document"),current=copy(entry.getJSONObject("current").getJSONObject("document"));
        Set<String> keys=new HashSet<>();Iterator<String> b=base.keys(),p=proposed.keys();while(b.hasNext())keys.add(b.next());while(p.hasNext())keys.add(p.next());
        JSONObject merged=copy(current);for(String key:keys){Object before=base.opt(key),after=proposed.opt(key);if(equal(before,after))continue;if(!preferPhone&&!equal(current.opt(key),before)&&!equal(current.opt(key),after))throw new JSONException("Both versions changed "+key+". Keep this conflict for review, or use the server version.");if(proposed.has(key))merged.put(key,after);else merged.remove(key);}
        entry.getJSONObject("desired").put("document",merged).put("revision",entry.getJSONObject("current").get("revision")).put("document_version",entry.getJSONObject("current").getInt("document_version")).remove("new_document");entry.put("desired_base_document",current);
        entry.remove("pending");entry.remove("blocked");entry.remove("blocked_message");entry.remove("other_local_draft");
    }
    static void resolveReviewedConflict(JSONObject state,String id,JSONObject reviewed,String choice)throws JSONException {
        JSONObject entry=state.getJSONObject("documents").getJSONObject(id);
        for(String key:new String[]{"blocked","current","desired","other_local_draft"}){
            if(!equal(entry.opt(key),reviewed.opt(key)))throw new JSONException("This playlist changed. Open the review again.");
        }
        if(!canReview(entry))
            throw new JSONException("Both versions need to be available. Connect and open the review again.");
        JSONObject theirs=reviewed.getJSONObject("current");
        switch(choice){
            case "mine" -> reviewKeepDraft(state,id,theirs,true);
            case "theirs" -> useServer(state,id,theirs);
            case "both" -> {
                saveConflictCopy(state,reviewed.getJSONObject("desired")," (my copy)");
                if(reviewed.has("other_local_draft"))
                    saveConflictCopy(state,reviewed.getJSONObject("other_local_draft")," (my earlier copy)");
                useServer(state,id,theirs);
            }
            default -> throw new IllegalArgumentException("Unknown playlist review choice");
        }
    }
    static boolean canReview(JSONObject entry){
        JSONObject blocked=entry.optJSONObject("blocked");
        if(blocked==null||!entry.has("current")||!entry.has("desired")||entry.optBoolean("hidden_by_server"))return false;
        String reason=blocked.optString("status");
        return !reason.equals("server_update_required")&&!reason.equals("deleted_on_server");
    }
    private static void saveConflictCopy(JSONObject state,JSONObject source,String suffix)throws JSONException {
        String kind=source.getString("kind"),id=UUID.randomUUID().toString();
        boolean smart="smart".equals(kind);
        JSONObject document=copy(source.getJSONObject("document"));
        String name=document.getString("name");
        while((name+suffix).getBytes(java.nio.charset.StandardCharsets.UTF_8).length>200)
            name=name.substring(0,name.offsetByCodePoints(name.length(),-1));
        document.put("name",name+suffix);
        if(smart)document.put("id",id);
        JSONObject envelope=new JSONObject().put("document_id",(smart?"smart_":"normal_")+id)
            .put("kind",kind).put("document_version",source.getInt("document_version")).put("new_document",true)
            .put("revision",smart?state.opt("smart_revision"):JSONObject.NULL).put("document",document)
            .put("creation_visibility","private");
        save(state,envelope,document);
    }
    static JSONArray orderedReferences(JSONObject envelope)throws JSONException {return new JSONArray(envelope.getJSONObject("document").getJSONArray("tracks").toString());}
    static List<String> mappedNormal(JSONObject envelope,JSONObject mappings)throws JSONException {
        List<String> out=new ArrayList<>();JSONArray refs=orderedReferences(envelope);
        for(int i=0;i<refs.length();i++){String id=mappings.optString(refs.getJSONObject(i).getString("track_key"));if(!id.isEmpty())out.add(id);}
        return out;
    }
}
