// Type-checked together with the generated client. Each `@ts-expect-error`
// line must be a mistake, or the TypeScript compiler reports it.
import { ApiError, createApiExampleTestClient, createStatsExampleTestClient } from "./client";

const api = createApiExampleTestClient({ headers: { Authorization: "Bearer fake" } });
const stats = createStatsExampleTestClient({ baseUrl: "http://localhost:3000" });

export async function useClient(): Promise<void> {
  const user = await api.getUsersById({ id: 12, query: { expand: ["a", "b"], "filter[name]": "x" } });
  const name: string = user.name;
  const firstName: string | undefined = user["first-name"];
  const nickname: string | null = user.nickname;
  // @ts-expect-error score can also be a string
  const score: number = user.score;
  // @ts-expect-error this field was never recorded
  user.missing;

  await api.postUsers({ body: { name: "Ann" } });
  // @ts-expect-error name is required
  await api.postUsers({ body: { age: 3 } });
  // @ts-expect-error id is required
  await api.getUsersById({});
  await api.postUpload({ body: new FormData() });
  await api.getTeamsByIdMembersById({ id: 1, id2: 2 });

  const online: boolean | undefined = (await api.getPresence())["someone"]?.online;
  const visits: number = (await stats.getUsersById({ id: 5 })).visits;
  const error = new ApiError(404, { problem: "not found" });
  console.log(name, firstName, nickname, score, online, visits, error.status, error.body);
}
