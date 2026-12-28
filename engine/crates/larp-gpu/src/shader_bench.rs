//! Times compute shaders on this PC's card: `LARP_BENCH_DXIL` names a folder of `*.dxil`, each with
//! one root UAV (u0, 256 KiB). For choosing between forms of the same operation by measurement.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

#[test]
#[ignore = "times shaders on the card, run alone with --nocapture"]
fn times_the_shaders_of_a_folder() {
    let Some(dir) = std::env::var_os("LARP_BENCH_DXIL") else { return };
    let groups: u32 = std::env::var("LARP_BENCH_GROUPS").ok().and_then(|v| v.parse().ok()).unwrap_or(16384);
    let host = crate::host::host().expect("a D3D12 card");
    let d = &host.device;
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "dxil")).collect();
    files.sort();
    let buffer = |heap, size, flags, state| {
        let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: size, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: flags,
            ..Default::default()
        };
        let mut out: Option<ID3D12Resource> = None;
        // SAFETY: valid buffer parameters on a live device.
        unsafe { d.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut out) }.unwrap();
        out.unwrap()
    };
    const SIZE: u64 = 256 << 10;
    let data = buffer(D3D12_HEAP_TYPE_DEFAULT, SIZE, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON);
    let up = buffer(D3D12_HEAP_TYPE_UPLOAD, SIZE, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ);
    let back = buffer(D3D12_HEAP_TYPE_READBACK, SIZE + 16, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
    // Ordinary numbers, a zero of each sign now and then.
    let mut seed = 1u32;
    let words: Vec<f32> = (0..SIZE as usize / 4).map(|i| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        match i % 61 { 0 => 0.0, 7 => -0.0, _ => (seed >> 8) as f32 / 16_777_216.0 - 0.5 }
    }).collect();
    let map = |r: &ID3D12Resource| {
        let mut p = std::ptr::null_mut();
        // SAFETY: a CPU-visible buffer.
        unsafe { r.Map(0, None, Some(&mut p)) }.unwrap();
        p.cast::<u8>()
    };
    // SAFETY: the upload buffer holds SIZE bytes.
    unsafe { std::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), map(&up), SIZE as usize) };
    let param = D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
        Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 } },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 1, pParameters: &param, ..Default::default() };
    let mut blob = None;
    // SAFETY: a valid description; the blob outlives its use.
    let root: ID3D12RootSignature = unsafe {
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).unwrap();
        let b = blob.unwrap();
        d.CreateRootSignature(0, std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize())).unwrap()
    };
    let mut stamps: Option<ID3D12QueryHeap> = None;
    // SAFETY: valid descriptions on a live device.
    let (queue, fence): (ID3D12CommandQueue, ID3D12Fence) = unsafe {
        d.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut stamps).unwrap();
        (d.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap(),
         d.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap())
    };
    let stamps = stamps.unwrap();
    // SAFETY: a live queue.
    let hz = unsafe { queue.GetTimestampFrequency() }.unwrap() as f64;
    let shaders: Vec<_> = files.iter().map(|f| {
        let code = std::fs::read(f).unwrap();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: the code lives through the call.
        let p: ID3D12PipelineState = unsafe { d.CreateComputePipelineState(&desc) }.unwrap();
        (f.file_stem().unwrap().to_string_lossy().into_owned(), p, Vec::new(), 0u64)
    }).collect();
    let mut shaders = shaders;
    let mut value = 0;
    for _ in 0..15 {
        for (_, pso, times, sum) in &mut shaders {
            // SAFETY: objects of the live device, kept until the fence says the card is done.
            unsafe {
                let alloc: ID3D12CommandAllocator = d.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let l: ID3D12GraphicsCommandList = d.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
                let turn = |from, to| {
                    let b = D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                            pResource: std::mem::ManuallyDrop::new(Some(data.clone())), Subresource: 0, StateBefore: from, StateAfter: to,
                        }) },
                        ..Default::default()
                    };
                    l.ResourceBarrier(&[b]);
                };
                l.CopyBufferRegion(&data, 0, &up, 0, SIZE);
                turn(D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
                l.SetComputeRootSignature(&root);
                l.SetComputeRootUnorderedAccessView(0, data.GetGPUVirtualAddress());
                l.SetPipelineState(&*pso);
                l.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                l.Dispatch(groups, 1, 1);
                l.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                turn(D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
                l.CopyBufferRegion(&back, 0, &data, 0, SIZE);
                l.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, SIZE);
                l.Close().unwrap();
                queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&l).unwrap())]);
                value += 1;
                queue.Signal(&fence, value).unwrap();
                while fence.GetCompletedValue() < value { std::thread::yield_now(); }
                let p = map(&back);
                let t = p.add(SIZE as usize).cast::<u64>();
                times.push((t.add(1).read() - t.read()) as f64 / hz * 1000.0);
                *sum = std::slice::from_raw_parts(p.add(SIZE as usize / 2).cast::<u32>(), SIZE as usize / 8)
                    .iter().fold(0xcbf2_9ce4_8422_2325, |h, &w| (h ^ u64::from(w)).wrapping_mul(0x100_0000_01b3));
            }
        }
    }
    for (name, _, times, sum) in &mut shaders {
        times.sort_by(f64::total_cmp);
        println!("{name:24} median {:8.3} ms  best {:8.3} ms  result {sum:016x}", times[times.len() / 2], times[0]);
    }
}
