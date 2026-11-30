package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.widget.*;
import org.json.*;

/** One remembered-server presentation for Library, Cast and Remote, backed by the host owner. */
final class SavedServersView extends LinearLayout {
    interface Select {void choose(JSONObject server);}
    private final Activity activity;
    private final Appearance colors;
    private final String role;
    private final Select select;
    private final boolean showActions;
    private final ServerRegistryClient client;
    private final ServerRegistryClient.Listener listener=this::render;
    SavedServersView(Activity activity,Appearance colors,String role,Select select){this(activity,colors,role,select,true);}
    SavedServersView(Activity activity,Appearance colors,String role,Select select,boolean showActions){
        super(activity);this.activity=activity;this.colors=colors;this.role=role;this.select=select;this.showActions=showActions;
        setOrientation(VERTICAL);client=ServerRegistryClient.get(activity);
    }
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();client.listen(listener);}
    @Override protected void onDetachedFromWindow(){client.unlisten(listener);super.onDetachedFromWindow();}
    private TextView text(String value){TextView label=new TextView(activity);label.setText(value);label.setTextColor(colors.text);label.setTextSize(16);label.setPadding(8,10,8,10);return label;}
    private Button button(String label,Runnable action){Button button=new Button(activity);button.setText(label);button.setAllCaps(false);button.setTextColor(colors.text);button.setBackground(Chrome.button(colors,false));button.setOnClickListener(v->action.run());return button;}
    private void send(String action,JSONObject args){client.command(action,args);}
    private void render(JSONObject snapshot,String error){
        removeAllViews();if(showActions){addView(text("Saved servers"));addView(text("Discovery does not join a station or change audio."));}
        if(!error.isEmpty())addView(text(error));
        if(showActions){LinearLayout actions=new LinearLayout(activity);
        actions.addView(button("Refresh",()->send("servers_refresh",null)),new LayoutParams(0,-2,1));
        actions.addView(button("Connect by address",()->edit(null,false)),new LayoutParams(0,-2,1));addView(actions);}
        if(snapshot==null)return;
        JSONArray rows=snapshot.optJSONArray("servers");if(rows==null)return;
        for(int i=0;i<rows.length();i++){
            JSONObject server=rows.optJSONObject(i);if(server==null)continue;
            if(!role.equals("remote")&&"control".equals(server.optString("kind")))continue;
            String label=server.optString("alias",server.optString("name","AMP Verse server"));
            String status=server.optString("status","offline");
            LinearLayout card=new LinearLayout(activity);card.setOrientation(VERTICAL);card.setBackground(Chrome.panel(colors,false));
            card.addView(text(label));card.addView(text(status.equals("online")?"Online":status.equals("connecting")?"Connecting…":"Offline"));
            JSONObject observed=server.optJSONObject("observation");CastIdentity casting=observed==null?null:CastIdentity.read(observed);
            if(casting!=null&&!casting.badge.isEmpty()){TextView badge=text("● "+casting.badge);badge.setTextColor(0xff63d783);card.addView(badge);card.addView(text(casting.receivers));}
            LinearLayout controls=new LinearLayout(activity);
            JSONObject caps=server.optJSONObject("capabilities");boolean player="control".equals(server.optString("kind"));boolean serverControls=caps!=null&&caps.optInt("full_web_ui")==1;
            card.addView(text(player?"Player · DJ controls":serverControls?"Library · Radio · Server controls":"Library · Listening"));
            String action=role.equals("remote")?(player?"Control":serverControls?"Open server":"Listen only"):"Select";
            Button choose=button(action,()->select.choose(server));choose.setEnabled(!role.equals("remote")||player||serverControls);choose.setContentDescription(action+" · "+label);controls.addView(choose,new LayoutParams(0,-2,1));
            controls.addView(button("Manage",()->manage(server)),new LayoutParams(0,-2,1));card.addView(controls);addView(card);
        }
        if(rows.length()==0)addView(text("Connect once to keep a server here."));
    }
    private void manage(JSONObject server){
        new AlertDialog.Builder(activity).setTitle(server.optString("alias",server.optString("name","Server"))).setItems(new String[]{"Rename","Edit address","Retry","Remove saved server"},(dialog,which)->{
            try{switch(which){case 0:edit(server,true);break;case 1:edit(server,false);break;case 2:send("servers_retry",new JSONObject().put("id",server.getString("id")));break;case 3:new AlertDialog.Builder(activity).setMessage("Remove this saved server? Current audio and downloaded music stay unchanged.").setNegativeButton("Cancel",null).setPositiveButton("Remove",(d,w)->{try{send("servers_remove",new JSONObject().put("id",server.getString("id")));}catch(Exception invalid){Toast.makeText(activity,"Could not remove server",Toast.LENGTH_LONG).show();}}).show();break;}}
            catch(Exception invalid){Toast.makeText(activity,"Could not change server",Toast.LENGTH_LONG).show();}
        }).show();
    }
    private void edit(JSONObject server,boolean rename){
        EditText input=new EditText(activity);input.setSingleLine(true);input.setText(server==null?"":server.optString(rename?"alias":"base",rename?server.optString("name"):""));input.setHint(rename?"Server name":"http://computer:8787");
        new AlertDialog.Builder(activity).setTitle(rename?"Rename server":"Server address").setView(input).setNegativeButton("Cancel",null).setPositiveButton("Save",(d,w)->{
            try{JSONObject args=new JSONObject();if(server!=null)args.put("id",server.getString("id"));args.put(rename?"name":"base",input.getText().toString());send(rename?"servers_rename":server!=null&&"control".equals(server.optString("kind"))?"servers_control":"servers_add",args);}
            catch(Exception invalid){Toast.makeText(activity,"Could not save server",Toast.LENGTH_LONG).show();}
        }).show();
    }
}
