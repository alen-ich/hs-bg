using System;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

static class GitHubUpdate {
    const string Project = "alen-ich/hs-bg";
    const string Latest = "https://api.github.com/repos/" + Project + "/releases/latest";
    const string Package = "HS-BG-Overlay-Windows-x64";
    const int MB = 1024 * 1024;

    public sealed class Release {
        public string tag_name { get; set; }
        public bool? draft { get; set; }
        public bool? prerelease { get; set; }
        public Asset[] assets { get; set; }
    }
    public sealed class Asset {
        public string name { get; set; }
        public string state { get; set; }
        public string digest { get; set; }
        public long size { get; set; }
    }

    static byte[] Fetch(string url, int limit, int seconds) {
        ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12;
        using (var client = new HttpClient(new HttpClientHandler {
            AllowAutoRedirect = false, UseCookies = false
        })) {
            client.DefaultRequestHeaders.UserAgent.ParseAdd("HS-BG-Overlay-Launcher");
            client.Timeout = TimeSpan.FromSeconds(seconds);
            client.MaxResponseContentBufferSize = limit;
            var uri = new Uri(url);
            for (int i = 0; i < 2; i++) {
                using (var response = client.GetAsync(uri).GetAwaiter().GetResult()) {
                    if (response.StatusCode == HttpStatusCode.OK)
                        return response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                    var next = response.Headers.Location;
                    if (url == Latest || (int)response.StatusCode < 300 || (int)response.StatusCode >= 400 ||
                        next == null || !next.IsAbsoluteUri || next.Scheme != "https" || !next.IsDefaultPort ||
                        next.UserInfo.Length != 0 || (next.Host != "release-assets.githubusercontent.com" &&
                        next.Host != "objects.githubusercontent.com"))
                        throw new IOException("GitHub HTTP " + (int)response.StatusCode);
                    uri = next;
                }
            }
            throw new IOException("Too many GitHub redirects.");
        }
    }

    internal static bool Check(string home) {
        return Check(home, Fetch);
    }

    internal static bool Check(string home, Func<string, int, int, byte[]> fetch) {
        var local = File.ReadAllText(Path.Combine(home, "release.txt"));
        var installed = Version.Parse(local.Split('|')[0]);
        var json = Encoding.UTF8.GetString(fetch(Latest, MB, 5));
        var release = new JavaScriptSerializer().Deserialize<Release>(json);
        if (release == null || release.draft != false || release.prerelease != false) return false;
        var tag = release.tag_name ?? "";
        if (!Regex.IsMatch(tag, @"\A[vV]?[0-9]+\.[0-9]+\.[0-9]+\z")) return false;
        var number = tag.TrimStart('v', 'V');
        if (Version.Parse(number) <= installed) return false;

        Asset asset = null;
        foreach (var suffix in new[] { "", "-v" + number, "-" + number }) {
            var name = Package + suffix + ".zip";
            asset = Array.Find(release.assets ?? new Asset[0], a => a.name == name && a.state == "uploaded");
            if (asset != null) break;
        }
        if (asset == null || asset.size <= 0 || asset.size > 96 * MB ||
            !Regex.IsMatch(asset.digest ?? "", @"\Asha256:[0-9a-fA-F]{64}\z"))
            throw new InvalidDataException("Missing or invalid Windows release asset.");
        string url = "https://github.com/" + Project + "/releases/download/" + tag + "/" + asset.name;
        var bytes = fetch(url, (int)asset.size, 90);
        using (var sha = SHA256.Create()) {
            if (bytes.Length != asset.size || !String.Equals(asset.digest.Substring(7),
                BitConverter.ToString(sha.ComputeHash(bytes)).Replace("-", ""), StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException("GitHub ZIP checksum mismatch.");
        }
        string stage = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        try {
            using (var zip = new ZipArchive(new MemoryStream(bytes, false), ZipArchiveMode.Read)) {
                Extract(zip, stage, "release.txt", 1024);
                var fields = File.ReadAllText(Path.Combine(stage, "release.txt")).Trim().Split('|');
                uint catalogue;
                if (fields.Length != 5 || fields[0] != number || !uint.TryParse(fields[2], out catalogue))
                    throw new InvalidDataException("Release manifest does not match the tag.");
                Extract(zip, stage, "hs-bg-overlay.exe", 128 * MB);
                Extract(zip, stage, "bg-names-" + catalogue + ".json", 64 * MB);
            }
            return Setup.Update(stage, home);
        } finally {
            Directory.Delete(stage, true);
        }
    }

    // Only fixed client filenames are extracted. Never run Setup.exe from the ZIP.
    static void Extract(ZipArchive zip, string stage, string name, int limit) {
        var entry = zip.GetEntry(name);
        if (entry == null || entry.Length <= 0 || entry.Length > limit)
            throw new InvalidDataException("Missing or invalid " + name);
        using (var input = entry.Open())
        using (var output = new FileStream(Path.Combine(stage, name), FileMode.CreateNew)) {
            var buffer = new byte[81920];
            int count;
            while ((count = input.Read(buffer, 0, buffer.Length)) > 0) {
                if (output.Length + count > entry.Length) throw new InvalidDataException("Oversized " + name);
                output.Write(buffer, 0, count);
            }
            if (output.Length != entry.Length) throw new InvalidDataException("Incomplete " + name);
        }
    }
}
