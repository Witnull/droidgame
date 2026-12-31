package tinydroid;

import android.app.IServiceConnection;
import android.content.*;
import android.content.pm.*;
import android.database.*;
import android.net.Uri;
import android.os.*;
import java.util.*;
import tinydroid.gms.*;

/**
 * Lean, telemetry-free in-process Google Play Services & Play Store compatibility layer.
 * Zero extra processes, minimal memory: answers package queries, Phenotype/GServices providers,
 * zero-UUID Advertising ID, AppSetId, Play Games guest stub, PlayCore (AssetPack/Update/Review),
 * Licensing, Billing unavailability, and IGmsServiceBroker routing so games never hang or crash.
 * Disable with `setprop tinydroid.gms 0`.
 */
final class Gms {
    static final String GMS = "com.google.android.gms";
    static final String VENDING = "com.android.vending";
    static final String GSF = "com.google.android.gsf";
    static final String GAMES = "com.google.android.play.games";

    static final int GMS_VERSION = 243632000;
    static final int VENDING_VERSION = 84281500;
    static final int GAMES_VERSION = 202408000;

    static final int GMS_UID = 10001;
    static final int VENDING_UID = 10002;
    static final int GAMES_UID = 10003;
    static final int GSF_UID = 10004;

    private static final String ACTION_AD_ID = "com.google.android.gms.ads.identifier.service.START";
    private static final String ACTION_REFERRER = "com.google.android.finsky.BIND_GET_INSTALL_REFERRER_SERVICE";
    private static final String ACTION_BILLING = "com.android.vending.billing.InAppBillingService.BIND";
    private static final String ACTION_ASSET_PACK = "com.google.android.play.core.assetpacks.BIND_ASSET_PACK_SERVICE";
    private static final String ACTION_LICENSING = "com.android.vending.licensing.ILicensingService";
    private static final String ACTION_APP_UPDATE = "com.google.android.play.core.install.BIND_UPDATE_SERVICE";
    private static final String ACTION_IN_APP_REVIEW = "com.google.android.finsky.BIND_IN_APP_REVIEW_SERVICE";

    private static final HashMap<String, ContentProvider> providers = new HashMap<>();

    static boolean on() {
        return Prefs.gms();
    }

    static boolean ownsPkg(String pkg) {
        return on() && (GMS.equals(pkg) || VENDING.equals(pkg) || GSF.equals(pkg) || GAMES.equals(pkg));
    }

    static boolean ownsAuth(String auth) {
        if (!on() || auth == null) return false;
        return auth.equals("com.google.android.gms.phenotype")
            || auth.startsWith("com.google.android.gms.phenotype.")
            || auth.equals("com.google.android.gsf.gservices")
            || auth.equals("com.google.android.gms.chimera");
    }

    static int uid(String pkg) {
        if (VENDING.equals(pkg)) return VENDING_UID;
        if (GAMES.equals(pkg)) return GAMES_UID;
        if (GSF.equals(pkg)) return GSF_UID;
        return GMS_UID;
    }

    static String[] pkgForUid(int uid) {
        if (!on()) return null;
        if (uid == GMS_UID) return new String[] { GMS };
        if (uid == VENDING_UID) return new String[] { VENDING };
        if (uid == GAMES_UID) return new String[] { GAMES };
        if (uid == GSF_UID) return new String[] { GSF };
        return null;
    }

    static ApplicationInfo appInfo(String pkg, int flags) {
        if (!ownsPkg(pkg)) return null;
        ApplicationInfo a = new ApplicationInfo();
        a.packageName = pkg;
        a.processName = pkg;
        a.uid = uid(pkg);
        a.enabled = true;
        a.targetSdkVersion = 34;
        a.minSdkVersion = 23;
        a.flags = ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_INSTALLED | ApplicationInfo.FLAG_HAS_CODE;
        a.sourceDir = a.publicSourceDir = "/system/framework/framework-res.apk";
        a.nativeLibraryRootDir = a.nativeLibraryDir = "/data/app-lib/" + pkg;
        a.seInfo = "default";
        a.dataDir = a.credentialProtectedDataDir = a.deviceProtectedDataDir = "/data/user/0/" + pkg;
        a.primaryCpuAbi = "arm64-v8a";
        a.nonLocalizedLabel = GMS.equals(pkg) ? "Google Play services"
            : VENDING.equals(pkg) ? "Google Play Store"
            : GAMES.equals(pkg) ? "Google Play Games"
            : "Google Services Framework";
        if ((flags & PackageManager.GET_META_DATA) != 0 && GMS.equals(pkg)) {
            Bundle m = new Bundle();
            m.putInt("com.google.android.gms.version", GMS_VERSION);
            a.metaData = m;
        }
        return a;
    }

    static PackageInfo packageInfo(String pkg, int flags) {
        if (!ownsPkg(pkg)) return null;
        PackageInfo p = new PackageInfo();
        p.packageName = pkg;
        if (GMS.equals(pkg)) {
            p.versionCode = GMS_VERSION;
            p.setLongVersionCode(GMS_VERSION);
            p.versionName = "24.36.32 (150400-0)";
        } else if (VENDING.equals(pkg)) {
            p.versionCode = VENDING_VERSION;
            p.setLongVersionCode(VENDING_VERSION);
            p.versionName = "42.8.15-31";
        } else if (GAMES.equals(pkg)) {
            p.versionCode = GAMES_VERSION;
            p.setLongVersionCode(GAMES_VERSION);
            p.versionName = "2024.08.53200";
        } else {
            p.versionCode = 30;
            p.setLongVersionCode(30);
            p.versionName = "11";
        }
        p.applicationInfo = appInfo(pkg, flags);
        p.firstInstallTime = p.lastUpdateTime = 1704067200000L;
        if ((flags & (PackageManager.GET_SIGNATURES | PackageManager.GET_SIGNING_CERTIFICATES)) != 0) {
            Signature sig = Pm.platformSignature();
            p.signatures = new Signature[] { sig };
            try {
                p.signingInfo = new SigningInfo(new PackageParser.SigningDetails(new Signature[] { sig }, 3, null, null));
            } catch (Throwable ignored) { }
        }
        return p;
    }

    static ProviderInfo providerInfo(String auth) {
        if (!ownsAuth(auth)) return null;
        ProviderInfo p = new ProviderInfo();
        p.authority = auth;
        p.packageName = auth.startsWith("com.google.android.gsf") ? GSF : GMS;
        p.name = "tinydroid.Gms$Provider";
        p.processName = p.packageName;
        p.enabled = true;
        p.exported = true;
        p.applicationInfo = appInfo(p.packageName, 0);
        return p;
    }

    static synchronized IContentProvider provider(String auth) {
        if (!ownsAuth(auth)) return null;
        ContentProvider cp = providers.get(auth);
        if (cp == null) {
            cp = new Provider(auth);
            cp.attachInfo(Boot.thread.getSystemContext(), providerInfo(auth));
            providers.put(auth, cp);
        }
        return cp.getIContentProvider();
    }

    private static boolean isVendingAction(String act) {
        return ACTION_REFERRER.equals(act)
            || ACTION_BILLING.equals(act)
            || ACTION_ASSET_PACK.equals(act)
            || ACTION_LICENSING.equals(act)
            || ACTION_APP_UPDATE.equals(act)
            || ACTION_IN_APP_REVIEW.equals(act);
    }

    private static boolean isBrokerAction(String act) {
        if (act == null || ACTION_AD_ID.equals(act)) return false;
        return (act.startsWith("com.google.android.gms.") || act.startsWith("com.google.android.location."))
            && act.endsWith(".START");
    }

    /** Services that games resolve via queryIntentServices / resolveService / bindService. */
    static ServiceInfo resolveService(Intent i) {
        if (!on() || i == null) return null;
        String act = i.getAction();
        boolean adId = ACTION_AD_ID.equals(act);
        boolean vending = isVendingAction(act);
        boolean broker = isBrokerAction(act);
        if (!adId && !vending && !broker) return null;
        String targetPkg = vending ? VENDING : GMS;
        String reqPkg = i.getPackage();
        if (reqPkg != null && !reqPkg.equals(targetPkg) && !(vending && GMS.equals(reqPkg))) return null;
        ServiceInfo s = new ServiceInfo();
        s.packageName = targetPkg;
        s.name = act;
        s.processName = targetPkg;
        s.enabled = true;
        s.exported = true;
        s.applicationInfo = appInfo(targetPkg, 0);
        return s;
    }

    static ResolveInfo resolveServiceInfo(Intent i) {
        ServiceInfo s = resolveService(i);
        if (s == null) return null;
        ResolveInfo r = new ResolveInfo();
        r.serviceInfo = s;
        r.match = 0x108000;
        r.isDefault = true;
        return r;
    }

    /** Intercepts startService() on virtual GMS/Vending intents without instantiating a service class. */
    static ComponentName startService(Intent i) {
        if (!on() || i == null) return null;
        ServiceInfo s = resolveService(i);
        if (s != null) return new ComponentName(s.packageName, s.name);
        ComponentName c = i.getComponent();
        if (c != null && ownsPkg(c.getPackageName())) return c;
        String pkg = i.getPackage();
        if (ownsPkg(pkg)) return new ComponentName(pkg, i.getAction() != null ? i.getAction() : pkg + ".Service");
        return null;
    }

    /** Immediately binds supported GMS/Play Store intents to in-process lean Binder responders. */
    static boolean bind(Intent i, IServiceConnection conn) {
        ServiceInfo s = resolveService(i);
        if (s == null) return false;
        String act = i.getAction();
        ComponentName cn = new ComponentName(s.packageName, s.name);
        IBinder binder;
        if (ACTION_AD_ID.equals(act)) binder = new TelemetrySink.AdIdBinder();
        else if (ACTION_REFERRER.equals(act)) binder = new VendingStub.ReferrerBinder();
        else if (ACTION_BILLING.equals(act)) binder = new VendingStub.BillingBinder();
        else if (ACTION_ASSET_PACK.equals(act)) binder = new VendingStub.AssetPackBinder(Boot.looper);
        else if (ACTION_LICENSING.equals(act)) binder = new VendingStub.LicensingBinder(Boot.looper);
        else if (ACTION_APP_UPDATE.equals(act)) binder = new VendingStub.AppUpdateBinder(Boot.looper);
        else if (ACTION_IN_APP_REVIEW.equals(act)) binder = new VendingStub.InAppReviewBinder(Boot.looper);
        else binder = new GmsBroker(act, Boot.looper);
        new Handler(Boot.looper).post(() -> {
            try { conn.connected(cn, binder, false); } catch (RemoteException ignored) { }
        });
        return true;
    }

    /** Zero-telemetry ContentProvider for phenotype, gservices, and chimera. */
    static final class Provider extends ContentProvider {
        private final String auth;
        Provider(String auth) { this.auth = auth; }
        public boolean onCreate() { return true; }
        public Cursor query(Uri uri, String[] proj, String sel, String[] args, String sort) {
            if ("com.google.android.gsf.gservices".equals(auth)) {
                return new MatrixCursor(new String[] { "key", "value" });
            }
            return new MatrixCursor(proj != null ? proj : new String[] { "name", "value" });
        }
        public String getType(Uri uri) { return null; }
        public Uri insert(Uri uri, ContentValues values) { return null; }
        public int delete(Uri uri, String sel, String[] args) { return 0; }
        public int update(Uri uri, ContentValues values, String sel, String[] args) { return 0; }
        public Bundle call(String method, String arg, Bundle extras) { return new Bundle(); }
    }
}
