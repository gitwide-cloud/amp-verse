package cloud.gitwide.ampverse;

import android.app.*;
import android.content.*;
import android.os.Bundle;
import android.widget.*;
import org.json.*;
import java.net.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

/** Account access is kept in AMP's existing encrypted credential store. */
public final class PlaylistServiceActivity extends Activity {
 final java.util.concurrent.ExecutorService work=java.util.concurrent.Executors.newSingleThreadExecutor();
 JSONObject access=new JSONObject();String link,kind;EditText field;TextView status;Button read,connect,save;volatile boolean closed;volatile ServerSocket callback;
 @Override public void onCreate(Bundle saved){super.onCreate(saved);try{link=getIntent().getStringExtra("url");if(link==null||link.length()>2048)throw new IOException("Paste one playlist link");kind=PlaylistService.source(link)[0];}catch(Exception e){fail(e);return;}
  LinearLayout body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);body.setPadding(20,20,20,30);ScrollView scroll=new ScrollView(this);scroll.setFitsSystemWindows(true);scroll.addView(body);setContentView(scroll);
  add(body,"Playlist source access",24);add(body,"Read song names only, then review Library matches in Downloader.",16);add(body,link,14);
  add(body,kind.equals("youtube")?"YouTube Data API key":"Spotify application client ID",18);field=new EditText(this);field.setSingleLine(true);if(kind.equals("youtube"))field.setInputType(129);body.addView(field);
  Button help=button("Service setup guide",()->startActivity(new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(kind.equals("youtube")?"https://developers.google.com/youtube/v3/getting-started":"https://developer.spotify.com/dashboard"))));body.addView(help);
  if(kind.equals("youtube"))add(body,"Public and unlisted playlists are supported. For private lists, use an account-enabled provider or an exported track list.",14);else add(body,"Register redirect URI: http://127.0.0.1:43871/callback",14);
  connect=button("Connect Spotify…",()->login());connect.setVisibility(kind.equals("spotify")?android.view.View.VISIBLE:android.view.View.GONE);body.addView(connect);
  save=button("Save access on this device",()->{capture();busy(true);work.execute(()->{try{PlaylistSync.playlistServiceAccess(this,access);done("Service access saved");}catch(Exception e){error(e);}});});body.addView(save);
  read=button("Read playlist",()->{capture();busy(true);work.execute(()->{try{PlaylistSync.playlistServiceAccess(this,access);JSONObject result=new PlaylistService().read(link,access,this);runOnUiThread(()->{if(!closed){setResult(RESULT_OK,new Intent().putExtra("playlist",result.toString()));finish();}});}catch(Exception e){error(e);}});});body.addView(read);
  body.addView(button("Cancel",()->finish()));status=add(body,"Reading saved service access…",16);busy(true);
  work.execute(()->{try{JSONObject stored=PlaylistSync.playlistServiceAccess(this);runOnUiThread(()->{if(closed)return;access=stored;field.setText(access.optString(kind.equals("youtube")?"youtube_key":"spotify_client"));busy(false);status.setText("Ready");});}catch(Exception e){error(e);}});
 }
 TextView add(LinearLayout body,String text,int size){TextView v=new TextView(this);v.setText(text);v.setTextSize(size);v.setPadding(0,12,0,8);body.addView(v);return v;}
 Button button(String text,Runnable action){Button b=new Button(this);b.setText(text);b.setAllCaps(false);b.setMinHeight((int)(48*getResources().getDisplayMetrics().density));b.setOnClickListener(v->action.run());return b;}
 void capture(){try{String key=kind.equals("youtube")?"youtube_key":"spotify_client";String next=field.getText().toString().trim();if(key.equals("spotify_client")&&!next.equals(access.optString(key))){access.remove("spotify_access");access.remove("spotify_refresh");access.remove("spotify_expires");}access.put(key,next);}catch(JSONException e){throw new IllegalStateException(e);}}
 void busy(boolean value){field.setEnabled(!value);read.setEnabled(!value);save.setEnabled(!value);connect.setEnabled(!value);if(status!=null)status.setText(value?"Working…":"Ready");}
 void done(String message){runOnUiThread(()->{if(!closed){busy(false);status.setText(message);}});}
 void error(Exception e){done(e instanceof IOException?e.getMessage():"Unable to complete playlist access. Check service setup and try again.");}
 void fail(Exception e){setResult(RESULT_CANCELED,new Intent().putExtra("error",e.getMessage()));Toast.makeText(this,e.getMessage(),Toast.LENGTH_LONG).show();finish();}
 void login(){capture();String client=access.optString("spotify_client");if(!client.matches("[A-Za-z0-9_-]{1,256}")){status.setText("Enter your Spotify application client ID first");return;}busy(true);
  work.execute(()->{try{String verifier=UUID.randomUUID().toString().replace("-","")+UUID.randomUUID().toString().replace("-",""),state=UUID.randomUUID().toString(),redirect="http://127.0.0.1:43871/callback";
   String challenge=android.util.Base64.encodeToString(MessageDigest.getInstance("SHA-256").digest(verifier.getBytes(StandardCharsets.US_ASCII)),android.util.Base64.URL_SAFE|android.util.Base64.NO_WRAP|android.util.Base64.NO_PADDING);
   try(ServerSocket server=new ServerSocket()){callback=server;server.bind(new InetSocketAddress(InetAddress.getByName("127.0.0.1"),43871),2);long end=android.os.SystemClock.elapsedRealtime()+180000;String authorize="https://accounts.spotify.com/authorize?"+PlaylistService.query("response_type","code","client_id",client,"redirect_uri",redirect,"scope","playlist-read-private playlist-read-collaborative","state",state,"code_challenge_method","S256","code_challenge",challenge);
    runOnUiThread(()->{if(closed)return;try{startActivity(new Intent(Intent.ACTION_VIEW,android.net.Uri.parse(authorize)));status.setText("Finish Spotify sign-in in the browser, then return here");}catch(ActivityNotFoundException e){try{server.close();}catch(IOException ignored){}status.setText("No browser is available for sign-in");}});
    String code=null;while(code==null&&!closed){long left=end-android.os.SystemClock.elapsedRealtime();if(left<=0)throw new IOException("Spotify sign-in timed out. Try connecting again.");server.setSoTimeout((int)left);try(Socket socket=server.accept()){socket.setSoTimeout((int)Math.min(left,10000));ByteArrayOutputStream line=new ByteArrayOutputStream();InputStream in=socket.getInputStream();int b;while((b=in.read())!=-1&&b!='\n'){if(line.size()>=8192)throw new IOException("Sign-in callback was too large");line.write(b);}String[] request=line.toString("US-ASCII").trim().split(" ");boolean valid=false;Map<String,String> values=new HashMap<>();if(request.length>=2&&request[0].equals("GET")){URI uri=new URI(request[1]);if(uri.getPath().equals("/callback")&&uri.getRawQuery()!=null){for(String p:uri.getRawQuery().split("&")){String[] pair=p.split("=",2);if(pair.length==2)values.put(URLDecoder.decode(pair[0],"UTF-8"),URLDecoder.decode(pair[1],"UTF-8"));}valid=state.equals(values.get("state"));}}
      String body=valid?"Return to AMP Verse. You may close this tab.":"Sign-in request did not match AMP Verse.";byte[] response=body.getBytes(StandardCharsets.UTF_8);OutputStream out=socket.getOutputStream();out.write(((valid?"HTTP/1.1 200 OK":"HTTP/1.1 400 Bad Request")+"\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: "+response.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));out.write(response);out.flush();if(valid){if(values.containsKey("error"))throw new IOException("Spotify sign-in was canceled or denied");code=values.get("code");if(code==null||code.isEmpty()||code.length()>4096)throw new IOException("Spotify did not return an authorization code");}}
    }if(closed)return;JSONObject token=new PlaylistService().request("https://accounts.spotify.com/api/token",null,PlaylistService.query("grant_type","authorization_code","code",code,"redirect_uri",redirect,"client_id",client,"code_verifier",verifier));PlaylistService.tokens(access,token);PlaylistSync.playlistServiceAccess(this,access);done("Spotify connected. Choose Read playlist.");
   }finally{callback=null;}
  }catch(Exception e){if(!closed)error(e);}});
 }
 @Override protected void onDestroy(){closed=true;ServerSocket socket=callback;if(socket!=null)try{socket.close();}catch(IOException ignored){}work.shutdownNow();super.onDestroy();}
}
