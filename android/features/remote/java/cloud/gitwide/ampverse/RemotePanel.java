package cloud.gitwide.ampverse;
import android.app.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;

/** Explicit desktop control through the existing Companion API. */
final class RemotePanel extends LinearLayout {
    private final Activity activity;private final Appearance colors;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final ExecutorService browsingWorker=Executors.newSingleThreadExecutor();
    private final ExecutorService discoveryWorkers=Executors.newFixedThreadPool(2);
    private final Button discoverButton;
    private final List<JSONObject> webServers = new ArrayList<>();
    private final TextView discoveryStatus;
    private final LinearLayout nearbyDevices;
    private LinearLayout stationDevices,connectedCard;
    private int discoveryGeneration,discoveryPending,discoveryFound,discoveryErrors;
    private final EditText address,password,search;private final TextView status,now;
    private final LinearLayout songs,controls;
    private LinearLayout connectionOptions,transport,libraryCard,basicControls;
    private Switch basicAutoMix;private boolean basicRemote,requestSupport;private Button basicRequests;
    private TextView connectedHost,outputRoute,deckStatus,diagnosticDetails,passwordPrompt;
    private Button shuffle,repeat,flagMix;
    private TextView mixReportStatus;
    private String connectedName="Connected computer";
    private final Map<String,String> hostNames=new HashMap<>(),hostSessions=new HashMap<>();
    private Switch autoMix; private boolean updatingAutoMix;
    private JSONObject latestState=new JSONObject();
    private JSONArray catalog=new JSONArray(),playlists=new JSONArray();
    private String base="",secret="",session="",deck="a",remoteStableId="";private volatile boolean closed;private boolean connected;
    private static String rememberedBase="",rememberedSecret="";
    private boolean restorePending=true,registryWasOnline,autoReconnect=true,registryRestoreInFlight;
    private final ServerRegistryClient.Listener registryListener=this::registryChanged;
    private int reconnectAttempts;
    private int searchGeneration; private Runnable pendingSearch;
    private volatile int generation;private final android.os.Handler handler=new android.os.Handler(android.os.Looper.getMainLooper());
    private final okhttp3.OkHttpClient socketClient=new okhttp3.OkHttpClient.Builder().pingInterval(10,TimeUnit.SECONDS).build();
    private okhttp3.WebSocket socket;
    private static volatile android.content.Context signingContext;
    RemotePanel(Activity a,Appearance c){this(a,c,true);}
    RemotePanel(Activity a,Appearance c,boolean background){super(a);activity=a;colors=c;signingContext=a.getApplicationContext();setOrientation(VERTICAL);setPadding(12,12,12,12);
        setBackground(Chrome.panel(colors,false));addView(label("Remote · your desktop",22));addView(label("Control its Player and DJ decks. Audio stays on the selected computer.",14));
        discoverButton=button("Discover devices",this::discover);discoverButton.setContentDescription("Discover AMP Verse devices");addView(discoverButton);
        discoveryStatus=label("Find Player, DJ and Cast hosts on your Wi-Fi.",14);addView(discoveryStatus);
        nearbyDevices=new LinearLayout(a);nearbyDevices.setOrientation(VERTICAL);addView(nearbyDevices);nearbyDevices.addView(new SavedServersView(a,c,"remote",this::chooseSaved,false));
        int connectionStart=getChildCount();
        address=field("http://192.168.1.50:8790",false);address.setText(a.getSharedPreferences("settings",0).getString("remote-server",""));address.setContentDescription("Desktop server address");passwordPrompt=label("",14);passwordPrompt.setVisibility(GONE);addView(passwordPrompt);password=field("Optional control password",true);password.setContentDescription("Desktop control password");
        if(address.getText().toString().equals(rememberedBase))password.setText(rememberedSecret);
        addView(button("Connect / Refresh",this::connect));
        addView(button("Disconnect remote",this::disconnect));connectionOptions=UiSections.fold(this,colors,"Connection settings",connectionStart);status=label("Choose a nearby computer or open Connection settings. Use Listen & Cast to stream a playlist on this phone or send audio to a speaker.",14);addView(status);now=label("Not connected",18);addView(now);
        controls=new LinearLayout(a);controls.setOrientation(VERTICAL);addView(controls);controls.setVisibility(GONE);
        row(controls,button("A",()->{deck="a";status.setText("Selected deck A");}),button("B",()->{deck="b";status.setText("Selected deck B");}));
        controls.addView(button("Choose desktop deck · A1–A3 / B1–B3",()->{String[] names={"Live A","Live B","A1","A2","A3","B1","B2","B3"},values={"a","b","a1","a2","a3","b1","b2","b3"};new AlertDialog.Builder(activity).setTitle("Desktop deck").setItems(names,(d,n)->{deck=values[n];status.setText("Selected "+names[n]+" · cue, seek and track loading target this deck");}).setNegativeButton("Close",null).show();}));
        transport=new LinearLayout(a);transport.setOrientation(VERTICAL);transport.setTag("remote-transport");
        row(transport,button("Play",()->command("play","deck","auto")),button("Pause",()->command("pause","deck","auto")),button("Stop",()->command("stop","deck","auto")));
        row(transport,button("Previous",()->command("previous")),button("Next",()->command("player_next")));
        shuffle=button("Shuffle",()->{JSONObject amp=latestState.optJSONObject("amp");if(amp!=null&&amp.has("shuffle"))command("player_options","shuffle",!amp.optBoolean("shuffle"));else status.setText("Shuffle state is unavailable. Refresh the host connection.");});
        repeat=button("Repeat",()->{JSONObject amp=latestState.optJSONObject("amp");if(amp!=null&&amp.has("repeat"))command("player_options","repeat",!amp.optBoolean("repeat"));else status.setText("Repeat state is unavailable. Refresh the host connection.");});row(transport,shuffle,repeat);
        row(controls,button("Restart cue",()->command("restart_cue","deck",deck)),button("Preload next",()->command("preload_next")),button("Mix next",()->command("mix_next","immediate",true)));
        autoMix=new Switch(a);autoMix.setMinHeight(dp(48));autoMix.setText("Auto Mix");autoMix.setTextColor(colors.text);Chrome.toggle(autoMix,colors);autoMix.setContentDescription("Auto Mix on uses the engine; off is manual");autoMix.setOnCheckedChangeListener((view,enabled)->{if(!updatingAutoMix)command("auto_dj","enabled",enabled);});controls.addView(autoMix);
        controls.addView(button("Mark selected song · Clean / Explicit",this::markContent));
        mixReportStatus=label("Mix reports unavailable on this host.",14);controls.addView(mixReportStatus);
        flagMix=button("Flag last mix",()->flagLastMix(null));flagMix.setEnabled(false);flagMix.setContentDescription("Flag last remote mix");
        flagMix.setOnLongClickListener(view->{String[] names={"Repeat song","Beats off","Bad timing","Volume jump","Energy jump","Vocal clash"},reasons={"repeat_song","beats_off","bad_timing","volume_jump","energy_jump","vocal_clash"};new AlertDialog.Builder(activity).setTitle("Flag last mix on "+connectedName).setItems(names,(dialog,index)->flagLastMix(reasons[index])).show();return true;});controls.addView(flagMix);
        transport.addView(button("Change playlist",this::choosePlaylist));
        controls.addView(label("Crossfader · A ↔ B",15));SeekBar fader=new SeekBar(a);Chrome.slider(fader,colors.accent);fader.setMax(100);fader.setMinimumHeight(dp(48));fader.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){command("set_crossfader","value",b.getProgress()/100.);}public void onProgressChanged(SeekBar b,int value,boolean user){}});controls.addView(fader);
        int advancedStart=controls.getChildCount();
        row(controls,button("Hype",()->command("set_style","style","hype")),button("Steady",()->command("set_style","style","steady")),button("Chill",()->command("set_style","style","chill")));
        controls.addView(label("Target energy",15));SeekBar energy=new SeekBar(a);Chrome.slider(energy,colors.accent);energy.setMax(100);energy.setMinimumHeight(dp(48));energy.setProgress(50);energy.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onStartTrackingTouch(SeekBar b){}public void onStopTrackingTouch(SeekBar b){command("set_energy","target",1.+9.*b.getProgress()/100.);}public void onProgressChanged(SeekBar b,int value,boolean user){}});controls.addView(energy);

        controls.addView(button("Deck tools · sync, stems and loops",this::deckTools));
        controls.addView(button("Google speakers on desktop",this::googleSpeakers));
        row(controls,button("Master −",()->command("adjust_volume","delta",-0.05)),button("Master +",()->command("adjust_volume","delta",0.05)));
        row(controls,button("Seek −10s",()->command("seek_relative","deck",deck,"seconds",-10)),button("Seek +10s",()->command("seek_relative","deck",deck,"seconds",10)));



        controls.addView(button("Progressive energy…",()->{final EditText value=new EditText(activity);value.setHint("Target energy 1–10");value.setInputType(8194);new AlertDialog.Builder(activity).setTitle("Reach target over 4 transitions").setView(value).setPositiveButton("Apply",(d,n)->{try{command("progression","target",Double.parseDouble(value.getText().toString()),"transitions",4,"hold",true);}catch(Exception e){status.setText("Enter energy from 1 to 10");}}).setNegativeButton("Cancel",null).show();}));
        controls.addView(button("Desktop transition techniques",()->{boolean[] enabled={true,true,true,true,true,true};new AlertDialog.Builder(activity).setTitle("Occasional Auto DJ techniques").setMultiChoiceItems(new String[]{"Scratch","Stutter","Tape brake","Filter sweep","Bass swap","Beatmatch"},enabled,(dialog,n,value)->enabled[n]=value).setPositiveButton("Apply",(dialog,n)->{JSONArray flags=new JSONArray();for(boolean value:enabled)flags.put(value);command("transition_settings","enabled",true,"techniques",flags,"every",4);}).setNeutralButton("All effects off",(dialog,n)->command("transition_settings","enabled",false,"techniques",new JSONArray().put(false).put(false).put(false).put(false).put(false).put(false),"every",4)).setNegativeButton("Cancel",null).show();}));
        for(int side=0;side<2;side++){final int s=side;controls.addView(label((s==0?"Left":"Right")+" desktop Cue Deck",17));row(controls,button("Play cue",()->cue(s,"play")),button("Pause cue",()->cue(s,"pause")),button("Stop cue",()->cue(s,"stop")));row(controls,button("Send → A",()->cue(s,"send","deck","a")),button("Send → B",()->cue(s,"send","deck","b")));controls.addView(label((s==0?"Left":"Right")+" desktop sampler",15));for(int r=0;r<3;r++){Button[] pads=new Button[3];for(int col=0;col<3;col++){final int pad=r*3+col+1;pads[col]=button("Pad "+pad,()->command("side_sampler","side",s,"pad",pad));}row(controls,pads);}}
        UiSections.fold(controls,colors,"More DJ controls",advancedStart);
        search=field("Title or artist…",false);search.setContentDescription("Search the whole host library for requests");songs=new LinearLayout(a);songs.setOrientation(VERTICAL);addView(songs);search.setVisibility(GONE);songs.setVisibility(GONE);
        search.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence t,int s,int count,int after){}public void onTextChanged(CharSequence t,int s,int before,int count){searchSongs();}public void afterTextChanged(android.text.Editable e){}});
        if(background)ServerRegistryClient.get(activity).listen(registryListener);
        buildCards();
    }
    private void buildCards(){
        removeAllViews();setBackgroundColor(android.graphics.Color.TRANSPARENT);setPadding(dp(6),dp(6),dp(6),dp(6));
        addView(label("Remote control",22));
        connectedHost=label("Not connected",16);
        connectedHost.setTag("remote-connection-status");
        connectedHost.setTypeface(null,android.graphics.Typeface.BOLD);
        addView(connectedHost);
        addView(button("Web UI",this::chooseWebServer),new LayoutParams(-1,-2));
        addView(status);
        LinearLayout host=new LinearLayout(activity);
        host.setOrientation(VERTICAL);
        connectedCard=host;
        host.setVisibility(GONE);
        addView(host,new LayoutParams(-1,-2));
        LinearLayout discovery=card("Available to control","remote-discovery-card");discoverButton.setText("Refresh");TextView discoveryHeading=(TextView)discovery.getChildAt(0);discovery.removeView(discoveryHeading);LinearLayout header=new LinearLayout(activity);boolean stackHeader=getResources().getConfiguration().fontScale>1.25f||getResources().getConfiguration().screenWidthDp<340;header.setOrientation(stackHeader?VERTICAL:HORIZONTAL);header.setGravity(android.view.Gravity.CENTER_VERTICAL);header.addView(discoveryHeading,stackHeader?new LayoutParams(-1,-2):new LayoutParams(0,-2,1));header.addView(discoverButton,new LayoutParams(stackHeader?-1:-2,-2));discovery.addView(header);discovery.addView(discoveryStatus);discovery.addView(nearbyDevices);
        stationDevices=new LinearLayout(activity);stationDevices.setOrientation(VERTICAL);stationDevices.setTag("remote-stations-list");discovery.addView(stationDevices);

        outputRoute=label("Choose a computer above. Audio stays on that computer.",14);host.addView(outputRoute);host.addView(now);host.addView(button("Host settings",this::openConnectionSettings));
        java.util.List<android.view.View> dj=new ArrayList<>();while(controls.getChildCount()>0){android.view.View child=controls.getChildAt(0);controls.removeViewAt(0);dj.add(child);}
        controls.setPadding(dp(8),dp(8),dp(8),dp(8));controls.setBackground(Chrome.panel(colors,false));controls.setTag("remote-controls-card");controls.addView(label("Remote controls",18));controls.addView(transport);
        controls.addView(button("Requests · search host library",()->{if(!connected)return;libraryCard.setVisibility(VISIBLE);search.setVisibility(VISIBLE);songs.setVisibility(VISIBLE);search.requestFocus();search.requestRectangleOnScreen(new android.graphics.Rect(0,0,search.getWidth(),search.getHeight()));((android.view.inputmethod.InputMethodManager)activity.getSystemService(android.content.Context.INPUT_METHOD_SERVICE)).showSoftInput(search,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);}));
        int first=controls.getChildCount();deckStatus=label("",14);controls.addView(deckStatus);for(android.view.View child:dj)controls.addView(child);UiSections.fold(controls,colors,"DJ decks & performance tools",first);addView(controls,new LayoutParams(-1,-2));
        basicControls=card("Live source controls","remote-basic-controls");basicControls.setVisibility(GONE);
        row(basicControls,button("Play",()->command("play","deck","auto")),button("Pause",()->command("pause","deck","auto")),button("Next",()->command("player_next")));
        row(basicControls,button("Mix now",()->command("mix_next","immediate",true)),button("Volume −",()->command("adjust_volume","delta",-.05)),button("Volume +",()->command("adjust_volume","delta",.05)));
        basicRequests=button("Requests · search host library",this::openRequests);basicRequests.setVisibility(GONE);basicControls.addView(basicRequests);
        basicAutoMix=new Switch(activity);basicAutoMix.setText("Auto Mix");basicAutoMix.setTextColor(colors.text);basicAutoMix.setMinHeight(dp(48));Chrome.toggle(basicAutoMix,colors);basicAutoMix.setOnCheckedChangeListener((v,enabled)->{if(!updatingAutoMix)command("auto_dj","enabled",enabled);});basicControls.addView(basicAutoMix);basicControls.addView(button("Change playlist",this::choosePlaylist));
        android.view.ViewGroup searchParent=(android.view.ViewGroup)search.getParent();if(searchParent!=null)searchParent.removeView(search);
        libraryCard=card("Requests · host library","remote-library-card");libraryCard.addView(label("Search the host's whole library. Request a song for its DJ; audio stays on the host. Its saved playlist rules still apply.",14));libraryCard.addView(search);libraryCard.addView(songs);libraryCard.setVisibility(GONE);
        diagnosticDetails=label("No connection problems reported.",14);connectionOptions.addView(diagnosticDetails);connectionOptions.setVisibility(GONE);
        LinearLayout connection=new LinearLayout(activity);connection.setOrientation(VERTICAL);connection.setBackground(Chrome.panel(colors,false));connection.setTag("remote-address-card");addView(connection,new LayoutParams(-1,-2));connection.addView(button("Add manually ▾",()->{if(connectionOptions.getVisibility()==VISIBLE)connectionOptions.setVisibility(GONE);else openConnectionSettings();}));connection.addView(connectionOptions);

        status.setText("Choose a computer to control. Audio stays there.");status.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);
    }
    private LinearLayout card(String title,String tag){LinearLayout card=new LinearLayout(activity);card.setOrientation(VERTICAL);card.setTag(tag);card.setPadding(dp(8),dp(6),dp(8),dp(6));card.setBackground(Chrome.panel(colors,false));LayoutParams params=new LayoutParams(-1,-2);params.setMargins(0,0,0,dp(8));addView(card,params);TextView heading=label(title,17);heading.setTypeface(null,android.graphics.Typeface.BOLD);card.addView(heading);return card;}
    private void openConnectionSettings(){
        connectionOptions.getViewTreeObserver().addOnGlobalLayoutListener(new android.view.ViewTreeObserver.OnGlobalLayoutListener(){
            public void onGlobalLayout(){
                connectionOptions.getViewTreeObserver().removeOnGlobalLayoutListener(this);if(closed)return;
                // Reveal address, guidance and password together using their laid-out bounds.
                connectionOptions.requestRectangleOnScreen(new android.graphics.Rect(0,address.getTop(),connectionOptions.getWidth(),password.getBottom()),false);
            }
        });
        connectionOptions.setVisibility(VISIBLE);connectionOptions.requestLayout();
    }
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private void problem(String action,Throwable error){registryRestoreInFlight=false;if(error.getMessage()!=null&&error.getMessage().startsWith("Unsupported source")){connected=false;pendingConnection("Unsupported source");status.setText(error.getMessage());return;}if(!connected&&connectedCard!=null)pendingConnection("Not connected");if(diagnosticDetails!=null)diagnosticDetails.setText(describe(error));status.setText(action+(error.getMessage()!=null&&(error.getMessage().contains("401")||error.getMessage().contains("403"))?" Check the password under Add manually.":" Check the address under Add manually."));}
    private TextView label(String text,int size){TextView v=new TextView(activity);v.setText(text);v.setTextSize(size);v.setTextColor(colors.text);v.setPadding(6,10,6,10);return v;}
    private EditText field(String hint,boolean secret){EditText v=new EditText(activity);v.setSingleLine(true);v.setMinHeight(dp(48));v.setHint(hint);v.setTextColor(colors.text);v.setHintTextColor(colors.muted);v.setInputType(android.text.InputType.TYPE_CLASS_TEXT|(secret?android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD:android.text.InputType.TYPE_TEXT_VARIATION_URI));addView(v);return v;}
    private Button button(String text,Runnable action){Button b=new Button(activity);b.setText(text);b.setAllCaps(false);b.setMinWidth(0);b.setMinimumWidth(0);b.setTextSize(14);b.setMinHeight((int)(48*getResources().getDisplayMetrics().density));b.setPadding(4,8,4,8);b.setTextColor(text.equals("A")||text.endsWith("→ A")?0xffffbf24:text.equals("B")||text.endsWith("→ B")?0xff22d4ed:Chrome.ink(colors,false));b.setBackground(Chrome.button(colors,false));b.setOnClickListener(v->action.run());return b;}
    private void row(LinearLayout target,Button...buttons){boolean stack=getResources().getConfiguration().fontScale>1.25f||getResources().getConfiguration().screenWidthDp<340;LinearLayout row=new LinearLayout(activity);row.setOrientation(stack?VERTICAL:HORIZONTAL);for(Button b:buttons)row.addView(b,stack?new LayoutParams(-1,-2):new LayoutParams(0,-2,1));target.addView(row);}
    private interface Work {JSONObject run()throws Exception;}
    private void submit(Work work,java.util.function.Consumer<JSONObject> done){submit(work,done,error->problem("Could not update playback.",error));}
    private void submit(Work work,java.util.function.Consumer<JSONObject> done,java.util.function.Consumer<Exception> failed){submitOn(worker,work,done,failed);}
    private void submitBrowse(Work work,java.util.function.Consumer<JSONObject> done,java.util.function.Consumer<Exception> failed){submitOn(browsingWorker,work,done,failed);}
    private void submitOn(ExecutorService executor,Work work,java.util.function.Consumer<JSONObject> done,java.util.function.Consumer<Exception> failed){if(closed)return;final int expected=generation;executor.execute(()->{if(closed||expected!=generation)return;try{JSONObject value=work.run();activity.runOnUiThread(()->{if(!closed&&expected==generation)done.accept(value);});}catch(Exception error){activity.runOnUiThread(()->{if(!closed&&expected==generation)failed.accept(error);});}});}

    private void pendingConnection(String label){
        connectedCard.setVisibility(GONE);connectedHost.setText(label);outputRoute.setText("Host playback is unchanged.");now.setText("Playback status unavailable");latestState=new JSONObject();controls.setVisibility(GONE);if(basicControls!=null)basicControls.setVisibility(GONE);search.setVisibility(GONE);songs.setVisibility(GONE);libraryCard.setVisibility(GONE);
    }
    private void disconnect(){autoReconnect=false;generation++;connected=false;session="";rememberedBase="";rememberedSecret="";if(socket!=null)socket.cancel();controls.setVisibility(GONE);if(basicControls!=null)basicControls.setVisibility(GONE);search.setVisibility(GONE);songs.setVisibility(GONE);latestState=new JSONObject();status.setText("Disconnected. Playback continues on the other device.");now.setText("Host playback continues independently.");connectedCard.setVisibility(GONE);connectedHost.setText("Not connected");outputRoute.setText("Choose a computer above. Audio stays on that computer.");libraryCard.setVisibility(GONE);}
    private void discover(){
        if(closed)return;
        ServerRegistryClient.get(activity).command("servers_refresh",null);
        discoveryStatus.setText("Refreshing saved servers. Offline servers stay listed.");
    }
    private void addControlHost(ControlDiscovery.Server host){
                    addDiscoveredCard(nearbyDevices,CastDiscovery.displayLabel(host.name,"AMP Verse computer"),"Player / DJ controls"+(host.passwordRequired?" · Password required":""),"Control",()->{
                        if(closed)return;
                        hostNames.put(host.url,CastDiscovery.displayLabel(host.name,"Connected computer"));hostSessions.put(host.url,host.id);if(!address.getText().toString().equals(host.url))password.setText("");
                        address.setText(host.url);
                        passwordPrompt.setVisibility(host.passwordRequired?VISIBLE:GONE);
                        if(host.passwordRequired){passwordPrompt.setText("Enter its control password for "+CastDiscovery.displayLabel(host.name,"this computer")+", then Connect.");openConnectionSettings();status.setText("Host selected · password required");password.requestFocus();}
                        else connect();
                    });
    }
    private void addStationHost(CastDiscovery.Server host){
                    if(host.fullWebUi){addDiscoveredCard(stationDevices,host.hostLabel,"Server · Library on demand","Web UI",()->openServer(host));return;}
                    addDiscoveredCard(stationDevices,host.hostLabel,CastDiscovery.displayLabel(host.name,"AMP Radio")+" · Update required for remote control","Update required",()->status.setText("Unsupported source: update this server for its event-driven web interface. No alternate control mode was selected."));
    }

    private void openServer(CastDiscovery.Server host){
        status.setText("Verifying server identity before opening its web interface…");
        submit(()->new JSONObject().put("url",CastDiscovery.verifiedWebUiUrl(host)),result->{
            try{activity.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW,android.net.Uri.parse(result.optString("url"))));status.setText("Opened server web interface · playback is unchanged. Sign in there only if this server requires it.");}
            catch(android.content.ActivityNotFoundException error){status.setText("No browser is available to open this server.");}
        },error->{if(diagnosticDetails!=null)diagnosticDetails.setText(describe(error));status.setText("Could not open this server. Check Wi-Fi and try again.");});
    }
    private void addDiscoveredCard(LinearLayout target,String host,String capabilities,String action,Runnable select){
        boolean stack=getResources().getConfiguration().fontScale>1.25f||getResources().getConfiguration().screenWidthDp<340;
        LinearLayout card=new LinearLayout(activity);card.setOrientation(stack?VERTICAL:HORIZONTAL);card.setGravity(android.view.Gravity.CENTER_VERTICAL);card.setPadding(dp(8),dp(6),dp(8),dp(6));card.setBackground(Chrome.panel(colors,false));
        android.widget.ImageView available=new android.widget.ImageView(activity);android.graphics.drawable.GradientDrawable dot=new android.graphics.drawable.GradientDrawable();dot.setShape(android.graphics.drawable.GradientDrawable.OVAL);dot.setColor(0xff63d783);available.setImageDrawable(dot);available.setContentDescription("Discovered nearby");LayoutParams dotSize=new LayoutParams(dp(8),dp(8));dotSize.setMargins(0,0,dp(6),0);card.addView(available,dotSize);
        LinearLayout identity=new LinearLayout(activity);identity.setOrientation(VERTICAL);TextView title=label(host,17);title.setTypeface(null,android.graphics.Typeface.BOLD);title.setCompoundDrawablesWithIntrinsicBounds(new CardIcon(activity,"computer",colors.text),null,null,null);title.setCompoundDrawablePadding(dp(6));identity.addView(title);identity.addView(label(capabilities,14));card.addView(identity,stack?new LayoutParams(-1,-2):new LayoutParams(0,-2,1));
        Button connect=button(action,select);if(action.equals("Control")){connect.setBackground(Chrome.button(colors,true));connect.setTextColor(Chrome.ink(colors,true));}connect.setContentDescription(action+" · "+host+" · "+capabilities);card.addView(connect,stack?new LayoutParams(-1,-2):new LayoutParams(-2,-2));target.addView(card,new LayoutParams(-1,-2));
    }
    private void discoveryFinished(int scan,boolean failed){
        if(closed||scan!=discoveryGeneration)return;
        if(failed)discoveryErrors++;
        discoveryPending--;
        if(discoveryPending==0){discoverButton.setEnabled(true);discoverButton.setText("Refresh");}
        discoveryStatus.setText(discoveryFound>0
            ?discoveryFound+" nearby device"+(discoveryFound==1?"":"s")+" · choose its action"+(discoveryPending>0?" · still searching…":discoveryErrors>0?" · some discovery unavailable":"")
            :discoveryPending>0?"Still searching this Wi-Fi…"
            :discoveryErrors>0?"Discovery unavailable. Check Wi-Fi, or enter the host address below."
            :"No hosts found. Use the same Wi-Fi, open desktop AMP Verse and enable Remote control in Library > Sources. You can also enter an address below.");
    }
    private static String describe(Throwable error){if(error instanceof java.net.ConnectException)return "Connection refused. Check desktop control is running on port 8790.";if(error instanceof java.net.UnknownHostException)return "Device unavailable: hostname not found.";if(error instanceof java.net.SocketTimeoutException)return "Device unavailable or connection lost (timeout).";return error.getMessage()==null?error.toString():error.getMessage();}
    private void registryChanged(JSONObject snapshot,String error){
        if(closed)return;
        webServers.clear();
        JSONArray available=snapshot==null?null:snapshot.optJSONArray("servers");
        if(available==null)return;
        for(int i=0;i<available.length();i++){
            JSONObject server=available.optJSONObject(i);
            if(hasWebUi(server))webServers.add(server);
        }
        if(!autoReconnect)return;
        String id=snapshot.optJSONObject("selected")==null?"":snapshot.optJSONObject("selected").optString("remote");
        JSONArray servers=available;
        for(int i=0;i<servers.length();i++){
            JSONObject server=servers.optJSONObject(i);if(server==null||!id.equals(server.optString("id"))||!"control".equals(server.optString("kind")))continue;
            boolean online="online".equals(server.optString("status"));boolean reconnect=!registryRestoreInFlight&&(restorePending||online&&!registryWasOnline&&!connected);
            restorePending=false;registryWasOnline=online;if(reconnect)chooseSaved(server);return;
        }
    }
    static boolean hasWebUi(JSONObject server){
        if(server==null||!"library".equals(server.optString("kind"))||server.optString("id").isEmpty())return false;
        JSONObject features=server.optJSONObject("capabilities");
        return features!=null&&features.optInt("full_web_ui")==1;
    }

    private void chooseWebServer(){
        List<JSONObject> choices=new ArrayList<>(webServers);
        if(choices.isEmpty()){
            status.setText("No server web pages found. Tap Refresh or add a server manually.");
            return;
        }
        if(choices.size()==1){
            openSavedWebServer(choices.get(0));
            return;
        }
        String[] labels=new String[choices.size()];
        for(int i=0;i<choices.size();i++){
            JSONObject server=choices.get(i);
            labels[i]=server.optString("alias",server.optString("name","AMP Verse"))+"\n"
                    +server.optString("base").replaceFirst("^https?://","");
        }
        new AlertDialog.Builder(activity).setTitle("Open a server web page")
                .setItems(labels,(dialog,index)->openSavedWebServer(choices.get(index)))
                .setNegativeButton("Cancel",null).show();
    }

    private void openSavedWebServer(JSONObject server){
        // Recheck the saved identity without changing which player Remote controls.
        String id=server.optString("id");
        status.setText("Checking the server…");
        submit(()->ModuleRpc.call(activity,"servers_access",new JSONObject().put("id",id)),access->{
            JSONObject verified=access.optJSONObject("server");
            if(!hasWebUi(verified)||!id.equals(verified.optString("id"))){
                status.setText("This server’s web page is unavailable. Tap Refresh and try again.");
                return;
            }
            try{
                activity.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW,
                        android.net.Uri.parse(verified.optString("base"))));
                status.setText("Opened the server in your browser.");
            }catch(android.content.ActivityNotFoundException | SecurityException unavailable){
                status.setText("Could not open your browser.");
            }
        },error->status.setText("Could not reach the server. Check Wi-Fi and tap Refresh."));
    }

    private void chooseSaved(JSONObject server){
        if("library".equals(server.optString("kind"))){
            openSavedWebServer(server);
            return;
        }
        autoReconnect=true;registryRestoreInFlight=true;
        try{
            submit(()->{JSONObject access=ModuleRpc.call(activity,"servers_access",new JSONObject().put("id",server.getString("id")));ModuleRpc.call(activity,"servers_select",new JSONObject().put("role","remote").put("id",server.getString("id")));return access;},access->{
                try{JSONObject verified=access.getJSONObject("server");address.setText(verified.getString("base"));hostSessions.remove(verified.getString("base"));password.setText(access.getString("password"));if(verified.optBoolean("password_required")&&access.getString("password").isEmpty()){
                    registryRestoreInFlight=false;passwordPrompt.setVisibility(VISIBLE);passwordPrompt.setText("Enter its control password for "+verified.optString("name","this computer")+", then Connect.");openConnectionSettings();password.requestFocus();status.setText("Host selected · password required");return;
                }connect();}catch(Exception invalid){status.setText("Could not reconnect to this player.");}
            });
        }catch(Exception invalid){status.setText("Saved server unavailable.");}
    }
    private void connect(){connect(false);}
    private void connect(boolean automatic){try{
        if(!automatic)reconnectAttempts=0;
        generation++;connected=false;pendingConnection("Connecting…");if(socket!=null){socket.cancel();socket=null;}
        CastClient validated=new CastClient(address.getText().toString(),"");base=validated.base;URI hostUri=new URI(base);if(hostUri.getPort()==-1)base=new URI(hostUri.getScheme(),null,hostUri.getHost(),8790,null,null,null).toString();secret=password.getText().toString();session="";
        String endpoint=base,credential=secret;controls.setVisibility(GONE);status.setText("Connecting…");
        submit(()->handshake(endpoint,credential),value->{
            registryRestoreInFlight=false;JSONObject info=value.optJSONObject("control");remoteStableId=info.optString("source_id");String advertised=hostSessions.get(endpoint);if(advertised!=null&&!advertised.equals(info.optString("session"))){problem("Host identity changed. Discover again.",new IOException("Host session changed"));return;}basicRemote="phone".equals(info.optString("role"))&&info.optJSONObject("capabilities")!=null&&info.optJSONObject("capabilities").optBoolean("basic_remote");
            requestSupport=!basicRemote||info.optJSONObject("capabilities").optBoolean("song_requests");basicRequests.setVisibility(requestSupport?VISIBLE:GONE);
            session=value.optJSONObject("control").optString("session");connectedName=ControlDiscovery.verifiedHostName(value.optJSONObject("control"),hostSessions.get(endpoint),hostNames.get(endpoint));outputRoute.setText("Audio plays on "+connectedName);connected=true;reconnectAttempts=0;rememberedBase=endpoint;rememberedSecret=credential;
            if(!info.optString("source_id").isEmpty())worker.execute(()->{try{ModuleRpc.call(activity,"servers_control",new JSONObject().put("base",endpoint).put("id",info.getString("source_id")).put("password",credential).put("select",true));}catch(Exception failure){activity.runOnUiThread(()->{if(!closed)status.setText("Connected, but server could not be saved. Open AMP Verse to save it.");});}});
            catalog=new JSONArray();playlists=new JSONArray();
            activity.getSharedPreferences("settings",0).edit().putString("remote-server",endpoint).apply();controls.setVisibility(basicRemote?GONE:VISIBLE);basicControls.setVisibility(basicRemote?VISIBLE:GONE);search.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);songs.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);libraryCard.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);if(basicRemote)outputRoute.setText("Controls this phone’s Player/DJ source. Its live cast destinations are unchanged.");showState(value.optJSONObject("state"));renderSongs();connected=false;controls.setVisibility(GONE);basicControls.setVisibility(GONE);search.setVisibility(GONE);songs.setVisibility(GONE);libraryCard.setVisibility(GONE);status.setText("Waiting for playback details…");openEvents(generation,endpoint,credential,session);
        },error->{if(automatic&&retryable(error))lost(generation,error);else problem("Could not connect.",error);});
    }catch(Exception error){problem("Could not connect.",error);}}
    private void openEvents(final int expected,String endpoint,String credential,String identity){
        worker.execute(()->{
            Map<String,String> signing=signedControl("GET","/api/v1/events",identity,new byte[0]);
            activity.runOnUiThread(()->{
                if(!closed&&expected==generation)openEvents(expected,endpoint,credential,identity,signing);
            });
        });
    }
    private void openEvents(final int expected,String endpoint,String credential,String identity,Map<String,String> signing){
        okhttp3.Request.Builder subscription=new okhttp3.Request.Builder().url(endpoint.replaceFirst("^http","ws")+"/api/v1/events").header("x-amp-password",credential).header("x-amp-session",identity);
        signing.forEach(subscription::header);
        okhttp3.Request request=subscription.build();
        socket=socketClient.newWebSocket(request,new okhttp3.WebSocketListener(){
            @Override public void onMessage(okhttp3.WebSocket ws,String text){if(text.length()>1024*1024){ws.cancel();return;}try{JSONObject state=new JSONObject(text);RemoteEventProtocol.requireSession(state,identity);activity.runOnUiThread(()->{if(!closed&&expected==generation){if(!connected){connectedCard.setVisibility(VISIBLE);connectedHost.setText("Connected to "+connectedName);status.setText("Controls are ready.");}connected=true;controls.setVisibility(basicRemote?GONE:VISIBLE);basicControls.setVisibility(basicRemote?VISIBLE:GONE);search.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);songs.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);libraryCard.setVisibility(basicRemote&&!requestSupport?GONE:VISIBLE);showState(state);}});}catch(Exception e){ws.cancel();}}
            @Override public void onFailure(okhttp3.WebSocket ws,Throwable error,okhttp3.Response response){activity.runOnUiThread(()->lost(expected,error));}
            @Override public void onClosed(okhttp3.WebSocket ws,int code,String reason){activity.runOnUiThread(()->lost(expected,new IOException("Connection lost")));}
        });
    }
    private static boolean retryable(Throwable error){return error instanceof java.net.ConnectException||error instanceof java.net.UnknownHostException||error instanceof java.net.SocketTimeoutException||error instanceof java.net.SocketException||error.getMessage()!=null&&(error.getMessage().startsWith("HTTP 503")||error.getMessage().startsWith("HTTP 502")||error.getMessage().startsWith("HTTP 504")||error.getMessage().startsWith("Host restarted"));}
    private void lost(int expected,Throwable error){
        if(closed||expected!=generation)return;generation++;connected=false;session="";ServerRegistryClient.get(activity).disconnected(remoteStableId);
        if(socket!=null){socket.cancel();socket=null;}pendingConnection("Disconnected · "+connectedName);
        libraryCard.setVisibility(GONE);diagnosticDetails.setText(describe(error));status.setText("Disconnected · "+describe(error)+". Select Connect to subscribe again.");
    }
    private void flagLastMix(String reason){if(!flagMix.isEnabled())return;if(reason==null)command("flag_last_transition");else command("flag_last_transition","reason",reason);}
    private void showMixReport(JSONObject amp){
        JSONObject report=amp==null?null:amp.optJSONObject("mix_report");
        boolean failed=report!=null&&!report.isNull("error")&&!report.optString("error").isEmpty();
        boolean available=report!=null&&report.optBoolean("ready")&&!report.isNull("last_id")&&!report.optString("last_id").isEmpty()&&!failed;
        flagMix.setEnabled(available);
        mixReportStatus.setText(failed?"Mix report: "+report.optString("error"):available?"Last mix: "+report.optString("outgoing")+" → "+report.optString("incoming")+(report.optBoolean("flagged")?" · Flagged":""):report==null?"Mix reports unavailable on this host.":report.optBoolean("ready")?"No mix recorded yet.":"Mix history is loading.");
    }
    private void showState(JSONObject state){
        if(state!=null)latestState=state;
        JSONObject amp=state==null?null:state.optJSONObject("amp");showMixReport(amp);if(amp==null){now.setText("Playback status unavailable");shuffle.setEnabled(false);repeat.setEnabled(false);shuffle.setText("Shuffle unavailable");repeat.setText("Repeat unavailable");return;}
        updatingAutoMix=true;autoMix.setChecked(amp.optBoolean("auto_dj_enabled"));if(basicAutoMix!=null)basicAutoMix.setChecked(amp.optBoolean("auto_dj_enabled"));updatingAutoMix=false;
        StringBuilder text=new StringBuilder(amp.isNull("current_song")?"No track":amp.optString("current_song"));
        text.append(" · ").append(amp.optString("playback_state","stopped")).append(" · ").append(amp.optBoolean("auto_dj_enabled")?"Auto Mix ON":"Auto Mix OFF");
        text.append("\nPlaylist: ").append(amp.isNull("playlist")?"None":amp.optString("playlist")).append(" · Master ").append(Math.round(amp.optDouble("master_level",0)*100)).append('%');
        JSONArray decks=state.optJSONArray("decks");if(decks!=null)for(int i=0;i<decks.length();i++){JSONObject d=decks.optJSONObject(i);if(d==null)continue;text.append("\n").append(d.optString("deck")).append(": ").append(d.optBoolean("loaded")?d.optString("title"):"Empty").append(" · ").append(d.optString("state"));}
        deckStatus.setText(text);
        now.setText((amp.isNull("current_song")?"No track selected":amp.optString("current_song"))+" · "+amp.optString("playback_state","stopped")+"\nPlaylist: "+(amp.isNull("playlist")?"None":amp.optString("playlist")));
        shuffle.setEnabled(amp.has("shuffle"));repeat.setEnabled(amp.has("repeat"));shuffle.setText(amp.has("shuffle")?"Shuffle · "+(amp.optBoolean("shuffle")?"On":"Off"):"Shuffle unavailable");repeat.setText(amp.has("repeat")?"Repeat · "+(amp.optBoolean("repeat")?"On":"Off"):"Repeat unavailable");shuffle.setSelected(amp.optBoolean("shuffle"));repeat.setSelected(amp.optBoolean("repeat"));
    }
    private void deckTools(){
        LinearLayout panel=new LinearLayout(activity);panel.setOrientation(VERTICAL);panel.setPadding(20,12,20,12);
        panel.addView(label("Selected LIVE deck "+deck.toUpperCase(Locale.ROOT),18));
        row(panel,button("Sync ON",()->command("deck_sync","deck",deck,"enabled",true)),button("Sync OFF",()->command("deck_sync","deck",deck,"enabled",false)));
        row(panel,button("Key Lock ON",()->command("deck_key_lock","deck",deck,"enabled",true)),button("Key Lock OFF",()->command("deck_key_lock","deck",deck,"enabled",false)));
        row(panel,button("Launch on grid",()->command("quantized_launch","deck",deck)),button("4-beat loop",()->command("deck_loop","deck",deck,"enabled",true,"beats",4)),button("Loop OFF",()->command("deck_loop","deck",deck,"enabled",false,"beats",4)));
        panel.addView(label("Prepared stems · processing stays on desktop",14));
        double[] levels={1,1,1};String[] names={"Vocals","Instruments","Beats"};
        JSONArray selected=latestState.optJSONArray("decks");if(selected!=null)for(int i=0;i<selected.length();i++){JSONObject d=selected.optJSONObject(i);if(d!=null&&d.optString("deck").equalsIgnoreCase(deck)){JSONArray saved=d.optJSONArray("stem_levels");if(saved!=null)for(int j=0;j<3;j++)levels[j]=saved.optDouble(j,1);}}
        for(int i=0;i<3;i++){final int band=i;panel.addView(label(names[i],14));SeekBar slider=new SeekBar(activity);slider.setMax(100);slider.setProgress((int)(levels[i]*100));slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){public void onStartTrackingTouch(SeekBar b){}public void onProgressChanged(SeekBar b,int value,boolean user){if(user)levels[band]=value/100.;}public void onStopTrackingTouch(SeekBar b){JSONArray values=new JSONArray();for(double level:levels)values.put((Object)Double.valueOf(level));command("deck_stems","deck",deck,"levels",values);}});panel.addView(slider);}
        new AlertDialog.Builder(activity).setTitle("Desktop deck controls").setView(panel).setPositiveButton("Done",null).show();
    }
    private void googleCommand(String operation,String receiver,String address){try{JSONObject value=new JSONObject().put("operation",operation);if(receiver!=null)value.put("receiver",receiver);if(address!=null)value.put("address",address);command("google_cast","operation",value);}catch(JSONException e){status.setText(e.getMessage());}}
    private void googleSpeakers(){
        JSONObject cast=latestState.optJSONObject("google_cast");JSONArray receivers=cast==null?null:cast.optJSONArray("receivers");
        ArrayList<String> names=new ArrayList<>();names.add("Search for speakers");names.add("Stop casting");names.add("Refresh this list");if(receivers!=null)for(int i=0;i<receivers.length();i++)names.add(receivers.optJSONObject(i).optString("name"));final JSONArray choices=receivers;
        new AlertDialog.Builder(activity).setTitle("Desktop Google Cast output").setItems(names.toArray(new String[0]),(dialog,n)->{if(n==0)googleCommand("discover",null,null);else if(n==1)googleCommand("stop",null,null);else if(n==2)googleSpeakers();else if(choices!=null){String server=activity.getSharedPreferences("settings",0).getString("cast-server","");if(server.isEmpty()){status.setText("Choose an AMP Cast server on the Cast screen first");return;}try{URI uri=new URI(new CastClient(server,"").base);String host=uri.getHost();if(host==null)host=server;googleCommand("start",choices.optJSONObject(n-3).optString("id"),host+":"+(uri.getPort()>0?uri.getPort():8787));}catch(Exception e){status.setText("Choose a valid Cast server address");}}}).setNegativeButton("Close",null).show();
    }
    private void markContent(){
        JSONArray cards=latestState.optJSONArray(deck.length()==1?"decks":"deck_layers");
        JSONObject selected=null;
        if(cards!=null)for(int i=0;i<cards.length();i++){JSONObject card=cards.optJSONObject(i);if(card!=null&&deck.equalsIgnoreCase(card.optString("deck")))selected=card;}
        if(selected==null||!selected.optBoolean("loaded")||selected.optString("advisory_token").length()!=64){status.setText("Content marking needs an analysed song and a supported host.");return;}
        final String expected=selected.optString("advisory_token"),target=deck;
        new AlertDialog.Builder(activity).setTitle("Mark "+selected.optString("title"))
            .setItems(new String[]{"Clean","Explicit","Unknown"},(dialog,index)->command("mark_content","deck",target,"value",new String[]{"Clean","Explicit","Unknown"}[index],"expected",expected))
            .setNegativeButton("Cancel",null).show();
    }
    private void command(String action,Object...fields){try{JSONObject body=new JSONObject().put("id","android-"+UUID.randomUUID()).put("action",action);for(int i=0;i<fields.length;i+=2)body.put(fields[i].toString(),fields[i+1]);String endpoint=base,credential=secret,identity=session;if(endpoint.isEmpty()||!connected)throw new IllegalArgumentException("Connect first");submit(()->{JSONObject reply=request(endpoint,credential,"/api/v1/command",body,identity);if(!reply.optBoolean("ok"))throw new IOException(reply.optString("error","Command rejected"));return reply;},reply->{String message=action.equals("request_song")?"Song requested on "+connectedName:action.equals("mark_content")?"Content marking requested on "+connectedName:"Source action accepted by "+connectedName;status.setText(message);if(action.equals("request_song"))Toast.makeText(activity,message,Toast.LENGTH_SHORT).show();},error->{if(action.equals("request_song")||action.equals("mark_content")){String message=(action.equals("mark_content")?"Content marking not confirmed: ":"Request not accepted: ")+describe(error);status.setText(message);Toast.makeText(activity,message,Toast.LENGTH_LONG).show();}else problem("Could not update playback.",error);});}catch(Exception error){status.setText(error.getMessage());}}
    private void cue(int side,String operation,Object...fields){try{JSONObject value=new JSONObject().put("operation",operation);for(int i=0;i<fields.length;i+=2)value.put(fields[i].toString(),fields[i+1]);command("cue_deck","side",side,"operation",value);}catch(Exception error){status.setText(error.getMessage());}}
    private void loadPlaylist(JSONObject p){if(p.optString("id").startsWith("regular_"))command("load_playlist","playlist",p.optString("id"));else command("load_smart_playlist","playlist",p.optString("id"),"execution","load_only");}
    static boolean supportsEvents(JSONObject info){return RemoteEventProtocol.supported(info);}
    static JSONObject handshake(String endpoint,String credential)throws Exception {
        JSONObject info=request(endpoint,credential,"/api/v1/info",null);
        if(info.optInt("protocol")!=1||!info.optString("service").equals("amp-control")||info.optString("session").isEmpty())throw new IOException("Incompatible version. Update the desktop AMP Verse host.");
        if(!supportsEvents(info))throw new IOException("Unsupported source: event subscription is required. Update the source device.");
        return new JSONObject().put("control",info);
    }
    private void choosePlaylist(){
        if(!connected)return;
        String endpoint=base,credential=secret,identity=session;
        status.setText("Loading playlist names…");
        submitBrowse(()->request(endpoint,credential,"/api/v1/playlists",null,identity),value->{
            if(!identity.equals(value.optString("session"))){status.setText("Host changed. Connect again.");return;}
            playlists=value.optJSONArray("playlists");if(playlists==null)playlists=new JSONArray();
            if(playlists.length()==0){status.setText(basicRemote?"Connected · no playlists saved on this phone yet":"Connected · no playlists saved on the desktop yet");return;}
            String[] names=new String[playlists.length()];for(int i=0;i<names.length;i++)names[i]=playlists.optJSONObject(i).optString("name");
            status.setText("Connected · choose a playlist");
            new AlertDialog.Builder(activity).setTitle(basicRemote?"Change phone playlist":"Change desktop playlist").setItems(names,(d,i)->loadPlaylist(playlists.optJSONObject(i))).setNegativeButton("Cancel",null).show();
        },error->problem("Could not load playlists. Playback stays connected.",error));
    }
    private void searchSongs(){
        final int queryGeneration=++searchGeneration;
        if(pendingSearch!=null)handler.removeCallbacks(pendingSearch);
        catalog=new JSONArray();renderSongs();
        String query=search.getText().toString().trim();if(!connected||query.isEmpty())return;
        final String endpoint=base,credential=secret,identity=session;
        pendingSearch=()->submitBrowse(()->request(endpoint,credential,"/api/v1/resources?scope=all&limit=25&q="+android.net.Uri.encode(query),null,identity),value->{
            if(queryGeneration!=searchGeneration)return;
            if(!identity.equals(value.optString("session"))){status.setText("Host changed. Connect again.");return;}
            catalog=value.optJSONArray("songs");if(catalog==null)catalog=new JSONArray();renderSongs();
            if(value.optInt("total")>catalog.length())songs.addView(label("Showing first 25 matches · refine your search",13));
        },error->{if(queryGeneration==searchGeneration)problem("Song search unavailable. Playback stays connected.",error);});
        handler.postDelayed(pendingSearch,350);
    }
    private void openRequests(){if(!connected||(basicRemote&&!requestSupport))return;libraryCard.setVisibility(VISIBLE);search.setVisibility(VISIBLE);songs.setVisibility(VISIBLE);search.requestFocus();search.post(()->{if(closed||!connected)return;search.requestRectangleOnScreen(new android.graphics.Rect(0,0,search.getWidth(),search.getHeight()));android.view.inputmethod.InputMethodManager keyboard=(android.view.inputmethod.InputMethodManager)activity.getSystemService(android.content.Context.INPUT_METHOD_SERVICE);if(keyboard!=null)keyboard.showSoftInput(search,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);});}
    private void requestSong(JSONObject song){command("request_song","song",song.optString("id"),"within",5);}
    private void renderSongs(){songs.removeAllViews();String query=search.getText().toString().toLowerCase(Locale.ROOT);int count=0;for(int i=0;i<catalog.length();i++){JSONObject song=catalog.optJSONObject(i);if(song==null)continue;if(count++>=100)break;songs.addView(button("Request · "+song.optString("title")+" · "+song.optString("artist","Unknown artist"),()->requestSong(song)));if(basicRemote)continue;songs.addView(button(song.optString("title")+" · "+song.optString("artist","Unknown artist"),()->new AlertDialog.Builder(activity).setTitle(song.optString("title")).setItems(new String[]{"Load → A","Load → B","Load left Cue Deck","Load right Cue Deck","Saved cues","Request in next 1–5 songs"},(d,n)->{if(n<2)command("call_song","song",song.optString("id"),"deck",n==0?"a":"b","execution","load_only");else if(n<4)cue(n-2,"load","song",song.optString("id"));else if(n==5){new AlertDialog.Builder(activity).setTitle("Play within how many songs?").setItems(new String[]{"1","2","3","4","5"},(a,j)->command("request_song","song",song.optString("id"),"within",j+1)).show();}else{JSONArray cues=song.optJSONArray("cues");if(cues==null)cues=new JSONArray();final JSONArray saved=cues;String[] names=new String[cues.length()];for(int j=0;j<names.length;j++)names[j]=cues.optJSONObject(j).optString("name")+" · "+cues.optJSONObject(j).optDouble("seconds");new AlertDialog.Builder(activity).setTitle("Load saved cue → "+deck.toUpperCase(Locale.ROOT)).setItems(names,(a,j)->command("call_song","song",song.optString("id"),"cue",saved.optJSONObject(j).optString("id"),"deck",deck,"execution","load_only")).show();}}).show()));}if(count>100)songs.addView(label("First 100 matches · refine search",13));}
    static JSONObject request(String base,String secret,String path,JSONObject body)throws Exception {return request(base,secret,path,body,"");}
    private static Map<String,String> signedControl(String method,String path,String session,byte[] body){
        android.content.Context context=signingContext;
        if(context==null)return Collections.emptyMap();
        try{
            JSONObject headers=ModuleRpc.call(context,"remote_control_headers",new JSONObject()
                    .put("method",method).put("path",path).put("session",session)
                    .put("body",new String(body,StandardCharsets.UTF_8)));
            Map<String,String> signed=new LinkedHashMap<>();
            for(java.util.Iterator<String> keys=headers.keys();keys.hasNext();){
                String name=keys.next();signed.put(name,headers.getString(name));
            }
            return signed;
        }catch(Exception unavailable){return Collections.emptyMap();}
    }
    static JSONObject request(String base,String secret,String path,JSONObject body,String identity)throws Exception {
        HttpURLConnection connection=(HttpURLConnection)new URL(base+path).openConnection();connection.setInstanceFollowRedirects(false);connection.setConnectTimeout(4000);connection.setReadTimeout(7000);if(!secret.isEmpty())connection.setRequestProperty("x-amp-password",secret);if(!identity.isEmpty())connection.setRequestProperty("x-amp-session",identity);
        byte[] bytes=body==null?new byte[0]:body.toString().getBytes(StandardCharsets.UTF_8);
        signedControl(body==null?"GET":"POST",path,identity,bytes).forEach(connection::setRequestProperty);
        try{if(body!=null){connection.setRequestMethod("POST");connection.setDoOutput(true);connection.setRequestProperty("Content-Type","application/json");try(OutputStream output=connection.getOutputStream()){output.write(bytes);}}int code=connection.getResponseCode();if(code<200||code>=300){String reason=code==401||code==403?"Could not control this device. Check pairing and its password.":"The device rejected this request";InputStream failure=connection.getErrorStream();if(failure!=null)try(InputStream input=failure;ByteArrayOutputStream message=new ByteArrayOutputStream()){byte[] buffer=new byte[512];int count;while(message.size()<4096&&(count=input.read(buffer,0,Math.min(buffer.length,4096-message.size())))!=-1)message.write(buffer,0,count);String text=message.toString("UTF-8");try{reason=new JSONObject(text).optString("error",reason);}catch(JSONException ignored){if(!text.isEmpty())reason=text.substring(0,Math.min(180,text.length()));}}throw new IOException("HTTP "+code+": "+reason);}try(InputStream input=connection.getInputStream();ByteArrayOutputStream output=new ByteArrayOutputStream()){byte[] buffer=new byte[8192];int n;while((n=input.read(buffer))!=-1){if(output.size()+n>8*1024*1024)throw new IOException("This response is too large; refine the song search");output.write(buffer,0,n);}JSONObject result=new JSONObject(output.toString("UTF-8"));if(!identity.isEmpty()&&path.equals("/api/v1/state")){JSONObject control=result.optJSONObject("control");if(control==null||!identity.equals(control.optString("session")))throw new IOException("Host session changed. Reconnect before sending more commands.");}return result;}}finally{connection.disconnect();}
    }
    void close(){ServerRegistryClient.get(activity).unlisten(registryListener);closed=true;generation++;discoveryGeneration++;discoveryWorkers.shutdownNow();handler.removeCallbacksAndMessages(null);if(socket!=null)socket.cancel();socketClient.dispatcher().executorService().shutdown();socketClient.connectionPool().evictAll();worker.shutdownNow();browsingWorker.shutdownNow();}
}
