using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media.Imaging;

static class WizardView {
    internal static Window Load(Assembly assembly) {
        Window view;
        using (var stream = assembly.GetManifestResourceStream("Wizard.xaml"))
            view = (Window)XamlReader.Load(stream);
        using (var stream = assembly.GetManifestResourceStream("rollbert.png")) {
            var image = new BitmapImage();
            image.BeginInit();
            image.CacheOption = BitmapCacheOption.OnLoad;
            image.StreamSource = stream;
            image.EndInit();
            ((Image)view.FindName("Logo")).Source = image;
        }
        return view;
    }
}
