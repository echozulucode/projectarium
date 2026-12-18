Feature: Project discovery
  As a developer
  I want distinct local projects
  So that reference copies stay out of my library

  Scenario: Overlapping roots include an ignored clone
    Given a repository ignores a reference clone
    When the developer includes the clone as another root
    Then only the parent repository appears

  Scenario: Linked worktrees
    Given a repository has a linked worktree
    When the developer scans both locations
    Then each checkout has its own identity
    And they share a repository group

  Scenario: Folder projects
    Given standalone notes and dependency documentation each have a README
    When the developer enables folder projects
    Then only the standalone notes appear
