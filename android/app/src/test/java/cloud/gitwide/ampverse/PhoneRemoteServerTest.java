package cloud.gitwide.ampverse;
import org.junit.Test;import static org.junit.Assert.*;import org.json.*;import java.net.*;import java.io.*;import java.nio.charset.StandardCharsets;import java.util.*;
public class PhoneRemoteServerTest {
 static final class Source implements PhoneRemoteServer.Backend{int commands;String action="";public JSONObject state()throws Exception{return new JSONObject().put("amp",new JSONObject().put("playback_state","paused"));}public JSONArray playlists()throws Exception{return new JSONArray().put(new JSONObject().put("id","saved").put("name","Saved playlist"));}public void command(JSONObject c)throws Exception{commands++;action=c.getString("action");}}
 static final class Reply{int code;JSONObject body;Reply(String raw)throws Exception{code=Integer.parseInt(raw.split(" ")[1]);body=new JSONObject(raw.substring(raw.indexOf("\r\n\r\n")+4));}}
 static Reply request(PhoneRemoteServer s,String method,String path,String password,String session,JSONObject body,String extra)throws Exception{String text=body==null?"":body.toString();try(Socket socket=new Socket("127.0.0.1",s.port())){socket.setSoTimeout(3000);String request=method+" "+path+" HTTP/1.1\r\nHost: 127.0.0.1:"+s.port()+"\r\n"+(password==null?"":"x-amp-password: "+password+"\r\n")+(session==null?"":"x-amp-session: "+session+"\r\n")+(body==null?"":"Content-Type: application/json\r\nContent-Length: "+text.getBytes(StandardCharsets.UTF_8).length+"\r\n")+extra+"\r\n"+text;socket.getOutputStream().write(request.getBytes(StandardCharsets.UTF_8));return new Reply(new String(socket.getInputStream().readAllBytes(),StandardCharsets.UTF_8));}}
 static JSONObject command(String id,String action)throws Exception{return new JSONObject().put("id",id).put("action",action);}
 @Test public void passwordFreeControlsRequirePairing() throws Exception {
  Source source=new Source();
  try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","",source)){
   Reply identity=request(server,"GET","/api/v1/identity",null,null,null,"");
   assertEquals(200,identity.code);
   String session=identity.body.getString("session");
   assertEquals(403,request(server,"GET","/api/v1/state",null,session,null,"").code);
   assertEquals(403,request(server,"POST","/api/v1/command",null,session,command("unpaired","player_next"),"").code);
   assertEquals(0,source.commands);
  }
 }
 @Test public void pairedPhoneCanControlTheSourceUntilItsKeyIsRemoved() throws Exception {
  var serverKey=PeerRosterTest.key();
  var phoneKey=PeerRosterTest.key();
  PeerRoster roster=PeerRoster.read(PeerRosterTest.proof(serverKey,phoneKey,"current"),
          "server","library","phone","current",PeerRosterTest.encode(serverKey));
  var active=PeerControlTrust.class.getDeclaredField("current");
  active.setAccessible(true);
  Object previous=active.get(null);
  Source source=new Source();
  try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","",source)){
   synchronized(PeerControlTrust.class){active.set(null,roster);}
   String session=request(server,"GET","/api/v1/identity",null,null,null,"").body.getString("session");
   JSONObject command=command("paired","player_next");
   assertEquals(200,request(server,"POST","/api/v1/command",null,session,command,
           signedControl(phoneKey,session,command)).code);
   assertEquals(1,source.commands);
   synchronized(PeerControlTrust.class){active.set(null,null);}
   JSONObject afterRemoval=command("peer-removed","player_next");
   assertEquals(403,request(server,"POST","/api/v1/command",null,session,afterRemoval,
           signedControl(phoneKey,session,afterRemoval)).code);
   assertEquals(1,source.commands);
  }finally{synchronized(PeerControlTrust.class){active.set(null,previous);}}
 }

 private static String signedControl(java.security.KeyPair key,String session,JSONObject command)throws Exception{
  String device="phone",nonce=UUID.randomUUID().toString();
  long time=System.currentTimeMillis();
  String target=DeviceSigning.controlTarget("/api/v1/command",session,command.toString().getBytes(StandardCharsets.UTF_8));
  java.security.Signature signer=java.security.Signature.getInstance("SHA256withECDSA");
  signer.initSign(key.getPrivate());
  signer.update(DeviceSigning.message("POST",target,device,time,nonce).getBytes(StandardCharsets.UTF_8));
  return "x-amp-device: "+device+"\r\nx-amp-device-time: "+time+"\r\nx-amp-device-nonce: "+nonce+
          "\r\nx-amp-device-signature: "+Base64.getEncoder().encodeToString(signer.sign())+"\r\n";
 }
 @Test public void readsArePassiveAndSessionBoundExplicitCommandsExecuteOnce()throws Exception{Source source=new Source();try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source)){Reply info=request(server,"GET","/api/v1/info","local-code",null,null,"");assertEquals(200,info.code);assertEquals("phone",info.body.getString("role"));assertEquals("websocket",info.body.getJSONObject("capabilities").getString("events"));String session=info.body.getString("session");assertEquals(200,request(server,"GET","/api/v1/state","local-code",session,null,"").code);assertEquals(200,request(server,"GET","/api/v1/playlists","local-code",session,null,"").code);assertEquals(0,source.commands);assertEquals(409,request(server,"POST","/api/v1/command","local-code","wrong",command("1","player_next"),"").code);assertEquals(0,source.commands);JSONObject next=command("1","player_next");assertEquals(200,request(server,"POST","/api/v1/command","local-code",session,next,"").code);assertEquals(200,request(server,"POST","/api/v1/command","local-code",session,next,"").code);assertEquals(1,source.commands);assertEquals("player_next",source.action);assertEquals(409,request(server,"POST","/api/v1/command","local-code",session,command("1","pause"),"").code);assertEquals(1,source.commands);}}
 @Test public void optionalPasswordAndBrowserBoundariesCannotBypassSourceControls()throws Exception{String password="local-code";Source source=new Source();try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone",password,source)){assertEquals(401,request(server,"GET","/api/v1/info","wrong",null,null,"").code);String session=request(server,"GET","/api/v1/info",password,null,null,"").body.getString("session");for(String header:new String[]{"Origin: http://evil.example\r\n","Sec-Fetch-Site: cross-site\r\n","Transfer-Encoding: chunked\r\n","Host: evil.example\r\n"}){Reply result=request(server,"POST","/api/v1/command",password,session,command("x","player_next"),header);assertTrue(result.code==400||result.code==403);}assertEquals(404,request(server,"GET","/api/v1/info?password="+password,password,null,null,"").code);assertEquals(404,request(server,"GET","/api/v1/resources",password,session,null,"").code);assertEquals(400,request(server,"POST","/api/v1/command",password,session,command("edit","delete_playlist"),"").code);assertEquals(0,source.commands);}}
 @Test public void onlyBoundedBasicActionsAreAccepted()throws Exception{for(JSONObject command:new JSONObject[]{command("p","play").put("deck","a"),command("v","adjust_volume").put("delta",1),command("a","auto_dj").put("enabled","true"),command("m","mix_next"),command("e","load_playlist").put("playlist","saved").put("execution","delete"),command("f","player_next").put("path","/private")}){try{PhoneRemoteServer.validate(command);fail(command.toString());}catch(IOException expected){}}PhoneRemoteServer.validate(command("p","play").put("deck","auto"));PhoneRemoteServer.validate(command("v","adjust_volume").put("delta",-.05));PhoneRemoteServer.validate(command("a","auto_dj").put("enabled",true));PhoneRemoteServer.validate(command("m","mix_next").put("immediate",true));PhoneRemoteServer.validate(command("l","load_playlist").put("playlist","saved"));}
 @Test public void listenerRestartRevokesTheOldSessionWithoutPlaybackMutation()throws Exception{Source source=new Source();String old;PhoneRemoteServer first=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source);old=request(first,"GET","/api/v1/info","local-code",null,null,"").body.getString("session");first.close();try(PhoneRemoteServer next=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source)){String fresh=request(next,"GET","/api/v1/info","local-code",null,null,"").body.getString("session");assertNotEquals(old,fresh);assertEquals(409,request(next,"POST","/api/v1/command","local-code",old,command("old","player_next"),"").code);assertEquals(0,source.commands);}}
 @Test public void acceptedCommandCarriesItsOriginalBoundedDeadlineAndCloseRevokesTheAdapter()throws Exception{
  java.util.concurrent.atomic.AtomicBoolean closed=new java.util.concurrent.atomic.AtomicBoolean();java.util.concurrent.atomic.AtomicLong deadline=new java.util.concurrent.atomic.AtomicLong();
  PhoneRemoteServer.Backend source=new PhoneRemoteServer.Backend(){public JSONObject state()throws Exception{return new JSONObject();}public JSONArray playlists(){return new JSONArray();}public void command(JSONObject c){fail("deadline-free command invoked");}public void command(JSONObject c,long captured){deadline.set(captured);}public void close(){closed.set(true);}};
  PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source);
  try{String session=request(server,"GET","/api/v1/info","local-code",null,null,"").body.getString("session");long before=System.nanoTime();assertEquals(200,request(server,"POST","/api/v1/command","local-code",session,command("bounded","player_next"),"").code);assertTrue(deadline.get()>before);assertTrue(deadline.get()-before<=java.util.concurrent.TimeUnit.SECONDS.toNanos(4));}finally{server.close();}assertTrue(closed.get());
 }
 @Test public void stablePublicIdentitySurvivesListenerRestartWithoutExposingControls()throws Exception{
  Source source=new Source();String oldSession;
  try(PhoneRemoteServer first=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source,"permanent-phone-id")){
   Reply identity=request(first,"GET","/api/v1/identity",null,null,null,"");assertEquals(200,identity.code);assertEquals("permanent-phone-id",identity.body.getString("source_id"));oldSession=identity.body.getString("session");assertEquals(401,request(first,"GET","/api/v1/state",null,oldSession,null,"").code);
  }
  try(PhoneRemoteServer next=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","local-code",source,"permanent-phone-id")){
   Reply identity=request(next,"GET","/api/v1/identity",null,null,null,"");assertEquals("permanent-phone-id",identity.body.getString("source_id"));assertNotEquals(oldSession,identity.body.getString("session"));assertEquals(0,source.commands);
  }
 }
 @Test public void requestSearchAndSubmissionUseTheSameAuthenticatedPhoneSession()throws Exception{
  java.util.concurrent.atomic.AtomicInteger sent=new java.util.concurrent.atomic.AtomicInteger();
  PhoneRemoteServer.Backend backend=new PhoneRemoteServer.Backend(){public JSONObject state()throws Exception{return new JSONObject();}public JSONArray playlists(){return new JSONArray();}public boolean supportsSongRequests(){return true;}public JSONObject resources(String query)throws Exception{assertEquals("rare artist",query);return new JSONObject().put("total",1).put("songs",new JSONArray().put(new JSONObject().put("id","last-song").put("title","Outside the playing playlist").put("artist","Rare Artist")));}public void command(JSONObject value)throws Exception{assertEquals("request_song",value.getString("action"));assertEquals("last-song",value.getString("song"));sent.incrementAndGet();}};
  try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,"Phone","secret",backend)){
   String session=request(server,"GET","/api/v1/info","secret",null,null,"").body.getString("session");String route="/api/v1/resources?scope=all&limit=25&q=rare%20artist";
   assertEquals(401,request(server,"GET",route,"wrong",session,null,"").code);
   assertEquals(409,request(server,"GET",route,"secret","old",null,"").code);
   Reply found=request(server,"GET",route,"secret",session,null,"");assertEquals(200,found.code);assertEquals(session,found.body.getString("session"));assertEquals("last-song",found.body.getJSONArray("songs").getJSONObject(0).getString("id"));assertEquals(0,sent.get());
   JSONObject song=command("request-one","request_song").put("song","last-song").put("within",5);
   assertEquals(200,request(server,"POST","/api/v1/command","secret",session,song,"").code);
   assertEquals(200,request(server,"POST","/api/v1/command","secret",session,song,"").code);assertEquals(1,sent.get());
  }
 }
}
