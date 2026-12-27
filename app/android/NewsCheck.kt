package com.pcparadisebd.app

import android.app.job.JobParameters
import android.app.job.JobService
import kotlin.concurrent.thread

/** Android wakes this while the app is closed. The work is in Rust: app/src/phone.rs. */
class NewsCheck : JobService() {
    override fun onStartJob(job: JobParameters): Boolean {
        thread {
            runCatching { System.loadLibrary("main"); check() }
            jobFinished(job, false)
        }
        return true
    }

    override fun onStopJob(job: JobParameters) = false // the next one comes by itself

    private external fun check()
}
