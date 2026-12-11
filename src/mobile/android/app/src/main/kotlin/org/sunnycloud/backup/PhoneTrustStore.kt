package org.sunnycloud.backup

import android.net.http.X509TrustManagerExtensions
import android.util.Log
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager
import uniffi.mobile_backup.ServerTrust
import uniffi.mobile_backup.TrustException
import uniffi.mobile_backup.TrustStore

/**
 * Which authority vouches for a server, by the app's network security config, which also accepts certificates the
 * user added. The platform verifier of the library has already accepted the chain once; it is checked again here,
 * against the store as it is now: a certificate the user removed since then is `NotTrusted`.
 */
class PhoneTrustStore : TrustStore {
    override fun trustOf(host: String, chain: List<ByteArray>): ServerTrust {
        try {
            val factory = CertificateFactory.getInstance("X.509")
            val shown = chain.map { factory.generateCertificate(it.inputStream()) as X509Certificate }
            val trust = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
            trust.init(null as KeyStore?)
            val check = X509TrustManagerExtensions(trust.trustManagers.filterIsInstance<X509TrustManager>().first())
            // The verified path ends at the authority that vouched for it.
            val path = check.checkServerTrusted(shown.toTypedArray(), AUTH_TYPE, host)
            return if (check.isUserAddedCertificate(path.last())) ServerTrust.USER_ADDED else ServerTrust.SYSTEM
        } catch (e: GeneralSecurityException) {
            Log.w(TAG, "the phone does not trust the server: ${e::class.simpleName}")
            throw TrustException.NotTrusted()
        }
    }

    private companion object {
        const val TAG = "PhoneTrustStore"

        /** Android ignores it, as the platform verifier says; it passes the same. */
        const val AUTH_TYPE = "RSA"
    }
}
