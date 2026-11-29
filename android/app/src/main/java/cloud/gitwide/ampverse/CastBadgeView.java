package cloud.gitwide.ampverse;

import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.View;
import android.widget.LinearLayout;
import androidx.appcompat.widget.AppCompatTextView;

/** Small status marker. The source/receiver route belongs in text, never inside this pill. */
final class CastBadgeView extends AppCompatTextView {
    CastBadgeView(Context context){
        super(context);
        LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT,LinearLayout.LayoutParams.WRAP_CONTENT);
        size.setMargins(dp(6),dp(2),dp(6),dp(5));setLayoutParams(size);
        setTextSize(12);setTypeface(null,Typeface.BOLD);setTextColor(0xffa5f3bd);
        setPadding(dp(8),dp(4),dp(8),dp(4));setMinHeight(0);setMinimumHeight(0);
        GradientDrawable pill=new GradientDrawable();pill.setColor(0xff173725);pill.setCornerRadius(dp(12));setBackground(pill);
        GradientDrawable dot=new GradientDrawable();dot.setShape(GradientDrawable.OVAL);dot.setColor(0xff65df8b);dot.setBounds(0,0,dp(6),dp(6));
        setCompoundDrawables(dot,null,null,null);setCompoundDrawablePadding(dp(5));
        setVisibility(View.GONE);
    }
    void showCasting(CastIdentity identity){
        boolean active=identity!=null&&!identity.badge.isEmpty();
        setText(active?identity.badge.replace(" CASTING",""):"");
        setContentDescription(active?identity.badge+". "+identity.receivers:"");setVisibility(active?View.VISIBLE:View.GONE);
    }
    private int dp(int value){return Math.round(value*getResources().getDisplayMetrics().density);}
}
