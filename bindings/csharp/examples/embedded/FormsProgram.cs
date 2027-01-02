// The program of Windows Forms around the page.
using System.Drawing;
using System.Windows.Forms;

internal sealed class FormsProgram : Form
{
    internal static void Run()
    {
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        Application.EnableVisualStyles();
        Application.Run(new FormsProgram());
    }

    // The window with its list and its own page.
    internal FormsProgram()
    {
        // All sizes are those of 100 %. Windows Forms scales them at the end.
        SuspendLayout();
        Text = "Preferences";
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        Size = new Size(560, 320);
        var general = new Label { Text = "A page of Windows Forms", Dock = DockStyle.Fill };
        // snippet: embedded-win32
        // The page that Nativane shows.
        var appearance = new FormsPage(new Nativane.App("dev.nativane.Embedded"), Page.Appearance)
        {
            Dock = DockStyle.Fill,
        };
        // end: embedded-win32
        var list = new ListBox { Dock = DockStyle.Left, Width = 160, IntegralHeight = false };
        list.Items.AddRange(["General", "Appearance"]);
        list.SelectedIndexChanged += (_, _) =>
        {
            general.Visible = list.SelectedIndex == 0;
            appearance.Visible = list.SelectedIndex == 1;
        };
        // The last one gets its place first.
        Controls.AddRange([general, appearance, list]);
        list.SelectedIndex = 1;
        ResumeLayout(false);
        PerformLayout();
    }
}
