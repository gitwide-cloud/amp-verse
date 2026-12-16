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
    private final boolean showActions,allowManagement;
    private final ServerRegistryClient client;
    private final ServerRegistryClient.Listener listener=this::render;
    SavedServersView(Activity activity,Appearance colors,String role,Select select){this(activity,colors,role,select,true);}
    SavedServersView(Activity activity,Appearance colors,String role,Select select,boolean showActions){this(activity,colors,role,select,showActions,true);}
    SavedServersView(Activity activity,Appearance colors,String role,Select select,boolean showActions,boolean allowManagement){
        super(activity);this.activity=activity;this.colors=colors;this.role=role;this.select=select;this.showActions=showActions;this.allowManagement=allowManagement;
        setOrientation(VERTICAL);client=ServerRegistryClient.get(activity);
    }
    @Override protected void onAttachedToWindow(){super.onAttachedToWindow();client.listen(listener);}
    @Override protected void onDetachedFromWindow(){client.unlisten(listener);super.onDetachedFromWindow();}
    private TextView text(String value){TextView label=new TextView(activity);label.setText(value);label.setTextColor(colors.text);label.setTextSize(16);label.setPadding(8,10,8,10);return label;}
    private Button button(String label,Runnable action){Button button=new Button(activity);button.setText(label);button.setAllCaps(false);button.setTextColor(colors.text);button.setBackground(Chrome.button(colors,false));button.setOnClickListener(v->action.run());return button;}
    private void send(String action,JSONObject args){client.command(action,args);}
    private void render(JSONObject snapshot,String error){
        removeAllViews();if(showActions){addView(text("Saved servers"));addView(text("Finding devices won't change what's playing."));}
        if(!error.isEmpty())addView(text(error));
        if(showActions){LinearLayout actions=new LinearLayout(activity);
        actions.addView(button("Refresh",()->send("servers_refresh",null)),new LayoutParams(0,-2,1));
        actions.addView(button("Add manually",()->edit(null,false)),new LayoutParams(0,-2,1));addView(actions);}
        if(snapshot==null)return;
        JSONArray rows=snapshot.optJSONArray("servers");if(rows==null)return;
        for(int i=0;i<rows.length();i++){
            JSONObject server=rows.optJSONObject(i);if(server==null)continue;
            if(!role.equals("remote")&&"control".equals(server.optString("kind")))continue;
            String label=server.optString("alias",server.optString("name","AMP Verse server"));
            String status=server.optString("status","offline");
            int tone=statusColor(status);
            LinearLayout card=new LinearLayout(activity);card.setOrientation(VERTICAL);card.setBackground(statusPanel(tone));card.setTag("server-card-"+status);
            LayoutParams spacing=new LayoutParams(-1,-2);spacing.setMargins(0,dp(4),0,dp(4));card.setLayoutParams(spacing);
            TextView title=text(label);title.setTextSize(18);title.setTypeface(null,android.graphics.Typeface.BOLD);card.addView(title);
            TextView state=text("● "+statusLabel(server,status));state.setTextColor(tone);state.setTypeface(null,android.graphics.Typeface.BOLD);card.addView(state);
            String details=details(server,status,!"listen".equals(role));if(!details.isEmpty()){TextView info=text(details);info.setTextColor(colors.muted);info.setTextSize(14);card.addView(info);}
            JSONObject observed=server.optJSONObject("observation");CastIdentity casting=observed==null?null:CastIdentity.read(observed);
            if(casting!=null&&!casting.badge.isEmpty()){TextView badge=text("● "+casting.badge);badge.setTextColor(0xff63d783);card.addView(badge);card.addView(text(casting.receivers));}
            LinearLayout controls=new LinearLayout(activity);
            JSONObject caps=server.optJSONObject("capabilities");boolean player="control".equals(server.optString("kind"));boolean serverControls=caps!=null&&caps.optInt("full_web_ui")==1;
            card.addView(text(player?"Player · DJ controls":serverControls?"Library · Server controls":"Library · Listening"));
            String action=role.equals("remote")?(player?"Control":serverControls?"Web UI":"Listen only"):"Select";
            Button choose=button(action,()->select.choose(server));choose.setEnabled(!role.equals("remote")||player||serverControls);choose.setContentDescription(action+" · "+label);controls.addView(choose,new LayoutParams(0,-2,1));
            if(allowManagement)controls.addView(button("Manage",()->manage(server)),new LayoutParams(0,-2,1));card.addView(controls);addView(card);
        }
        if(rows.length()==0)addView(text("Connect once to keep a server here."));
    }
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    /** Green online, amber while checking, red offline. The status is also written as a word. */
    static int statusColor(String status){return "online".equals(status)?0xff3ddc84:"connecting".equals(status)?0xffffc107:0xffff5252;}
    private android.graphics.drawable.Drawable statusPanel(int tone){
        android.graphics.drawable.GradientDrawable panel=new android.graphics.drawable.GradientDrawable();
        panel.setColor(blend(colors.surface,tone,0.12f));
        panel.setStroke(dp(3),tone);panel.setCornerRadius(dp(14));return panel;
    }
    static int blend(int base,int tint,float amount){
        int r=Math.round(android.graphics.Color.red(base)*(1-amount)+android.graphics.Color.red(tint)*amount);
        int g=Math.round(android.graphics.Color.green(base)*(1-amount)+android.graphics.Color.green(tint)*amount);
        int b=Math.round(android.graphics.Color.blue(base)*(1-amount)+android.graphics.Color.blue(tint)*amount);
        return android.graphics.Color.rgb(r,g,b);
    }
    static String statusLabel(JSONObject server,String status){
        if("online".equals(status))return "Online";
        if("connecting".equals(status))return "Checking…";
        long seen=server.optLong("last_seen",0);
        return seen<=0?"Offline":"Offline · last seen "+ago(System.currentTimeMillis()-seen);
    }
    static String ago(long millis){
        long minutes=Math.max(0,millis/60000);
        if(minutes<1)return "just now";if(minutes<60)return minutes+" min ago";
        long hours=minutes/60;if(hours<24)return hours+" h ago";
        long days=hours/24;return days==1?"yesterday":days+" days ago";
    }
    static String details(JSONObject server,String status){return details(server,status,true);}
    private static String details(JSONObject server,String status,boolean showAddress){
        java.util.List<String> parts=new java.util.ArrayList<>();
        String base=server.optString("base","");if(showAddress&&!base.isEmpty())parts.add(base.replaceFirst("^https?://",""));
        if(server.has("password_required"))parts.add(server.optBoolean("password_required")?"Password needed":"No password");
        JSONObject observed=server.optJSONObject("observation");
        if("online".equals(status)&&observed!=null&&observed.has("running"))parts.add(observed.optBoolean("running")?"Playing":"Idle");
        return String.join(" · ",parts);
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
