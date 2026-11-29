"""Source guard for both station marker call sites; device test measures real Android layout."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]

class CastBadgeLayoutSourceTest(unittest.TestCase):
    def test_all_station_markers_use_compact_view(self):
        panel = (ROOT / "features/cast/java/cloud/gitwide/ampverse/CastPanel.java").read_text()
        self.assertEqual(2, panel.count("new CastBadgeView(activity)"))
        self.assertNotIn("0xff8ce6a9", panel)
        self.assertNotRegex(panel, r"badge\.setText\(")

    def test_opening_station_controls_is_local_and_next_to_hero(self):
        panel = (ROOT / "features/cast/java/cloud/gitwide/ampverse/CastPanel.java").read_text()
        opening = panel.split("private void controlSource(){", 1)[1].split("private void icon(", 1)[0]
        self.assertIn("sourceControlsCard.setVisibility(VISIBLE)", opening)
        for forbidden in ["reveal(", ".post(", "performClick(", "listener.listen", "command("]:
            self.assertNotIn(forbidden, opening)
        self.assertIn("program.addView(sourceControlsCard)", panel)

    def test_explicit_wrap_content_and_short_visual_label(self):
        badge = (ROOT / "app/src/main/java/cloud/gitwide/ampverse/CastBadgeView.java").read_text()
        self.assertRegex(badge, r"new LinearLayout.LayoutParams\(LinearLayout.LayoutParams.WRAP_CONTENT,LinearLayout.LayoutParams.WRAP_CONTENT\)")
        self.assertNotIn("MATCH_PARENT", badge)
        visual = re.search(r"setText\((.*?)\);", badge).group(1)
        self.assertNotIn("receivers", visual)
        self.assertIn('replace(" CASTING","")', visual)
        self.assertIn("setContentDescription", badge)
        self.assertIn("setCompoundDrawables(dot", badge)

if __name__ == "__main__":
    unittest.main()
